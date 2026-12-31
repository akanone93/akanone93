// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How `messages` reaches a person: what `parties` and `consent` know, and the gateways behind
//! the connectors of the type `message_delivery`. An address is read for one delivery, handed
//! to the gateway and forgotten; it stands in no log and no error.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use kit_contract::{Code, Language, PersonalText};
use kit_ids::{Clock as _, Instant, PartyId, SystemClock};
use kit_program::ask::NotDone;
use messages::{
    Answer, MessageChannel, Parcel, People, Provider, Reach, Silent, Standing, Waiting,
};
use serde_json::json;
use standing::Live;

use crate::net::{Class, Kind, Net, Outward, Said, minted, step, text};
use crate::texts::Told;

/// The purpose under which an address is read and a text is handed over.
const DELIVERY: &str = "delivery";
/// The most hand-overs whose times are remembered.
const REMEMBERED: usize = 10_000;
/// How far back an enquiry looks for a hand-over whose time was lost with a restart: longer
/// than any text waits.
const LOOK_BACK: i64 = 7 * 24 * 3_600_000;

/// The number or address of a parcel is opened here: to hand it to the gateway.
struct HandedOver;

impl kit_class::Purpose for HandedOver {
    fn name(&self) -> &'static str {
        "messages.delivery"
    }
}

/// What other modules know of a person.
pub(crate) struct Directory {
    pub(crate) net: Arc<Net>,
    pub(crate) told: Arc<Live<Told>>,
    /// The offset of the zone of the institution, in minutes.
    pub(crate) offset: Box<dyn Fn() -> Option<i16> + Send + Sync>,
}

fn standing_of(state: &str) -> Option<Standing> {
    Some(match state {
        "PROSPECT" | "ACTIVE" | "RESTRICTED" => Standing::Active,
        "CLOSED" => Standing::Closed,
        "DECEASED" => Standing::Deceased,
        "ERASED" => Standing::Erased,
        _ => return None,
    })
}

impl People for Directory {
    fn reach(&self, party: PartyId) -> Waiting<'_, Result<Option<Reach>, Silent>> {
        Box::pin(async move {
            let party = party.to_string();
            let Some(found) = self.net.masked(&party).await.map_err(|_| Silent)? else {
                return Ok(None);
            };
            let marketing = self.net.consented(&party, "MARKETING", None, &[]);
            let language = match found.language {
                Some(language) => Language::parse(&language).map_err(|_| Silent)?,
                None => self.told.now().language.clone(),
            };
            Ok(Some(Reach {
                standing: standing_of(&found.state).ok_or(Silent)?,
                language,
                sms: found.phone,
                email: found.email,
                // A consent that nobody confirms is none (`MSG-041`).
                marketing: marketing.await.unwrap_or(false),
                utc_offset_minutes: (self.offset)().ok_or(Silent)?,
                quiet: None,
                previous_sms: false,
                previous_email: false,
            }))
        })
    }

    fn name<'a>(&'a self, party: PartyId, _: &'a Language) -> Waiting<'a, Option<String>> {
        Box::pin(async move { self.net.masked(&party.to_string()).await.ok()??.name })
    }

    fn staff_phone<'a>(&'a self, _: &'a PersonalText) -> Waiting<'a, Option<bool>> {
        // `staff` tells no module the number of a person: no test is sent.
        Box::pin(async { None })
    }
}

/// One gateway.
pub(crate) struct Gateway {
    net: Arc<Net>,
    kind: Kind,
    channel: MessageChannel,
    /// The connector: under this name it reports what became of a text.
    name: String,
    /// When a hand-over was tried first and last, by its key.
    tried: Mutex<BTreeMap<String, (Instant, Instant)>>,
}

/// The gateways of the configuration; the order is that in which they are asked.
pub(crate) fn gateways(net: &Arc<Net>) -> Vec<Arc<dyn Provider>> {
    let all = [
        (Kind::Push, MessageChannel::Push),
        (Kind::Sms, MessageChannel::Sms),
        (Kind::SmsSecond, MessageChannel::Sms),
        (Kind::Email, MessageChannel::Email),
    ];
    let known = all.into_iter().filter_map(|(kind, channel)| {
        let name = net.connector(kind)?.to_owned();
        let (net, tried) = (net.clone(), Mutex::default());
        let gateway: Arc<dyn Provider> = Arc::new(Gateway {
            net,
            kind,
            channel,
            name,
            tried,
        });
        Some(gateway)
    });
    known.collect()
}

/// The reference under which the gateway reports; its own, or else the key that it was given.
fn reference(said: &Said, key: &str) -> Answer {
    let own = said.reference.as_deref().or(Some(key));
    let named = own.and_then(|own| Code::parse(own).ok());
    named
        .or_else(|| Code::parse(key).ok())
        .map_or(Answer::Unclear, Answer::Accepted)
}

/// What an answer to a hand-over means. Only a complete answer is believed.
fn handed(answer: Result<Said, NotDone>, key: &str) -> Answer {
    match answer {
        Ok(said) if said.class == Class::Refused => Answer::Refused,
        Ok(said) => reference(&said, key),
        // The gate or the connector refused the call itself: no text has left.
        Err(NotDone::NotSent | NotDone::Refused(_)) => Answer::NotReceived,
        Err(NotDone::Unknown(_)) => Answer::Unclear,
    }
}

/// What an answer to an enquiry means.
fn asked(answer: Result<Said, NotDone>, key: &str) -> Answer {
    let Ok(said) = answer else {
        return Answer::Unclear;
    };
    if said.class == Class::Refused {
        // The gateway does not know the request.
        return Answer::NotReceived;
    }
    match text(&said.content, "state").as_deref() {
        Some("queued" | "sent" | "delivered") => reference(&said, key),
        Some("failed" | "expired") => Answer::Refused,
        _ => Answer::Unclear,
    }
}

impl Gateway {
    /// Where the parcel goes; nothing where nobody knows an address.
    async fn address(&self, parcel: &Parcel) -> Result<Option<String>, NotDone> {
        if self.channel == MessageChannel::Push {
            let token = parcel.push_token.as_ref();
            return Ok(token.map(|token| token.reveal_for(&HandedOver).clone()));
        }
        if let Some(number) = &parcel.number {
            return Ok(Some(number.reveal_for(&HandedOver).clone()));
        }
        // `parties` gives only the address of now (`MSG-042` waits for the one before).
        let Some(party) = parcel.party.filter(|_| !parcel.previous) else {
            return Ok(None);
        };
        let kind = match self.channel {
            MessageChannel::Email => "email",
            _ => "phone",
        };
        self.net.contact(&party.to_string(), DELIVERY, kind).await
    }

    fn remember(&self, key: &str) {
        let now = SystemClock.now();
        let mut tried = self.tried.lock().unwrap_or_else(PoisonError::into_inner);
        if tried.len() >= REMEMBERED {
            tried.retain(|_, (_, last)| {
                now.unix_millis().saturating_sub(last.unix_millis()) < 3_600_000
            });
        }
        tried
            .entry(key.to_owned())
            .and_modify(|(_, last)| *last = now)
            .or_insert((now, now));
    }

    async fn hand_over(&self, parcel: &Parcel) -> Answer {
        let Ok(address) = self.address(parcel).await else {
            // `parties` was asked, the gateway was not.
            return Answer::NotReceived;
        };
        let Some(to) = address else {
            return Answer::Refused;
        };
        let (Ok(key), Ok(message)) = (
            step(&["message", &self.name, &parcel.key]),
            minted("msg", &[&parcel.key]),
        ) else {
            return Answer::NotReceived;
        };
        let words = parcel.text.reveal_for(&HandedOver);
        let content = json!({"message_id": message, "channel": self.channel.code(), "to": to,
            "text": words, "data": [], "priority": if parcel.code { "high" } else { "normal" },
            "valid_until": parcel.until.to_string(), "contains_code": parcel.code});
        let owner = parcel.party.map(|party| party.to_string());
        let what = Outward {
            kind: self.kind,
            operation: "Send",
            purpose: DELIVERY,
            owner: owner.as_deref(),
            consent: None,
        };
        self.remember(&parcel.key);
        handed(self.net.outward(what, &key, &content).await, key.as_str())
    }

    async fn enquired(&self, parcel: &str) -> Answer {
        let (Ok(key), Some(fresh)) = (step(&["message", &self.name, parcel]), self.net.fresh())
        else {
            return Answer::Unclear;
        };
        let now = SystemClock.now();
        let known = {
            let tried = self.tried.lock().unwrap_or_else(PoisonError::into_inner);
            tried.get(parcel).copied()
        };
        let (first, last) = known.unwrap_or_else(|| {
            let early = now.unix_millis().saturating_sub(LOOK_BACK);
            (Instant::from_unix_millis(early).unwrap_or(now), now)
        });
        let content = json!({"enquiry": {"enquired_key": key.as_str(), "enquired_number": 1,
            "first_sent_at": first.to_string(), "last_sent_at": last.to_string(),
            "was_accepted": false}});
        let what = Outward {
            kind: self.kind,
            operation: "GetStatus",
            purpose: DELIVERY,
            owner: None,
            consent: None,
        };
        asked(self.net.outward(what, &fresh, &content).await, key.as_str())
    }
}

impl Provider for Gateway {
    fn name(&self) -> &str {
        &self.name
    }

    fn channel(&self) -> MessageChannel {
        self.channel
    }

    fn send<'a>(&'a self, parcel: &'a Parcel) -> Waiting<'a, Answer> {
        Box::pin(self.hand_over(parcel))
    }

    fn status<'a>(&'a self, key: &'a str) -> Waiting<'a, Answer> {
        Box::pin(self.enquired(key))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::Value;

    use super::*;

    const KEY: &str = "018f3c2a-0000-7000-8000-000000000001";

    fn said(class: Class, content: Value, reference: Option<&str>) -> Said {
        Said {
            class,
            content,
            reference: reference.map(str::to_owned),
        }
    }

    // Verifies: MSG-015, MSG-016.
    #[test]
    fn only_a_clear_answer_ends_a_hand_over() {
        let code = |text: &str| Answer::Accepted(Code::parse(text).unwrap());
        let done = said(Class::Done, Value::Null, Some("ref-1"));
        assert_eq!(handed(Ok(done), KEY), code("ref-1"));
        // Without a reference that can be stored, the gateway reports under the key.
        for reference in [None, Some("a b\n")] {
            let done = said(Class::Accepted, Value::Null, reference);
            assert_eq!(handed(Ok(done), KEY), code(KEY));
        }
        let refused = said(Class::Refused, Value::Null, None);
        assert_eq!(handed(Ok(refused), KEY), Answer::Refused);
        assert_eq!(handed(Err(NotDone::NotSent), KEY), Answer::NotReceived);
        assert_eq!(handed(Err(NotDone::Unknown(None)), KEY), Answer::Unclear);
    }

    // Verifies: MSG-016.
    #[test]
    fn an_enquiry_without_a_known_state_says_nothing() {
        let state = |state: &str| said(Class::Done, json!({"state": state}), None);
        assert!(matches!(asked(Ok(state("sent")), KEY), Answer::Accepted(_)));
        assert_eq!(asked(Ok(state("expired")), KEY), Answer::Refused);
        for unclear in [state("lost"), said(Class::Done, Value::Null, None)] {
            assert_eq!(asked(Ok(unclear), KEY), Answer::Unclear);
        }
        for down in [NotDone::NotSent, NotDone::Unknown(None)] {
            assert_eq!(asked(Err(down), KEY), Answer::Unclear);
        }
        let unknown = said(Class::Refused, Value::Null, None);
        assert_eq!(asked(Ok(unknown), KEY), Answer::NotReceived);
    }

    // Verifies: MSG-018.
    #[test]
    fn an_unknown_state_of_a_person_reaches_nobody() {
        assert_eq!(standing_of("RESTRICTED"), Some(Standing::Active));
        assert_eq!(standing_of("DECEASED"), Some(Standing::Deceased));
        assert_eq!(standing_of("MERGED"), None);
    }
}
