// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Questions to `movement`.

use kit_contract::{UuidText, Value, Wire as _};
use kit_ids::{OutletId, PartyId};
use kit_money::{Currency, Money};
use kit_program::ask::NotDone;
use serde_json::{Map, json};

use super::{
    END_MANDATE, GET_MANDATE, GET_STATE, Net, PUT_MANDATE, QUOTE, REPORT_RESULT, SUBMIT, text,
    unread,
};

/// One side of a movement: the word of its kind, such as `WALLET`, and its reference.
pub(crate) type End<'a> = (&'a str, &'a str);

/// What is asked for a quote.
pub(crate) struct QuoteBody<'a> {
    pub(crate) movement_type: &'a str,
    pub(crate) source: End<'a>,
    pub(crate) destination: End<'a>,
    pub(crate) amount: Money,
    pub(crate) reference: Option<&'a str>,
    /// The mandate and the number of its execution.
    pub(crate) mandate: Option<(&'a str, u32)>,
    /// What a program has signed for this payment.
    pub(crate) order: Option<&'a Value>,
    /// The parent movement and the word of the relation, such as `REFUNDS`.
    pub(crate) parent: Option<(&'a str, &'a str)>,
    /// Whether the money stays with the person who asks: this is never refused for terms that
    /// were not accepted.
    pub(crate) own: bool,
    /// Whether the money only waits until this module says that the service was given.
    pub(crate) service_step: bool,
    /// The outlet of an agent at which the person stands, and the one that gets float.
    pub(crate) counter: Option<At<'a>>,
    pub(crate) counter_receiver: Option<At<'a>>,
}

/// An outlet and the agent to whom its float belongs.
#[derive(Clone, Copy)]
pub(crate) struct At<'a> {
    pub(crate) agent: PartyId,
    pub(crate) outlet: OutletId,
    pub(crate) number: &'a str,
    pub(crate) name: &'a str,
}

impl At<'_> {
    fn write(&self) -> Value {
        json!({"agentPartyId": self.agent.to_string(), "outlet": {
            "outletId": self.outlet.to_string(),
            "outletNumber": self.number, "outletName": self.name}})
    }
}

fn end((kind, reference): End<'_>) -> Value {
    json!({"kind": format!("MOVEMENT_ENDPOINT_KIND_{}", kind.to_uppercase()),
        "reference": reference})
}

/// An identifier as the structured reference of a movement: capital letters, digits and hyphens,
/// at most 35 characters (movement.md §2.1). No part of it can be taken for the number of a card
/// or a telephone: groups have six characters, and a UUID shows its digits as letters.
pub(crate) fn referring(id: &str) -> String {
    let Some((kind, rest)) = id.split_once('_') else {
        let letter = |c: char| match c {
            '0'..='9' => "GHIJKLMNOP"
                .chars()
                .nth(usize::try_from(c.to_digit(10)?).ok()?),
            '-' => None,
            _ => Some(c.to_ascii_uppercase()),
        };
        return id.chars().filter_map(letter).collect();
    };
    let mut text = kind.to_ascii_uppercase();
    for (at, c) in rest.chars().enumerate() {
        if at.is_multiple_of(6) {
            text.push('-');
        }
        text.push(c.to_ascii_uppercase());
    }
    text
}

/// The identifier behind [`referring`], where it has a kind. Another text becomes one that no
/// module knows.
pub(crate) fn referred(reference: &str) -> String {
    let text = reference.to_ascii_lowercase();
    let (kind, rest) = text.split_once('-').unwrap_or(("", &text));
    format!("{kind}_{}", rest.replace('-', ""))
}

/// An offer of the engine. What the module does not find in it as it asked is no offer.
pub(crate) struct Quoted(Map<String, Value>);

impl Quoted {
    pub(crate) fn text(&self, name: &str) -> Option<String> {
        self.0.get(name)?.as_str().map(str::to_owned)
    }

    pub(crate) fn money(&self, name: &str) -> Option<Money> {
        Money::accept(self.0.get(name)?.clone()).ok()
    }

    pub(crate) fn id(&self) -> Option<String> {
        self.text("quoteId")
    }

    /// The fees and the taxes that the payer bears, in minor units of this currency.
    pub(crate) fn charges(&self, currency: Currency) -> Option<(i64, i64)> {
        let (mut fee, mut tax) = (0_i64, 0_i64);
        let lines = match self.0.get("charges") {
            Some(lines) => lines.as_array()?.as_slice(),
            None => &[],
        };
        for line in lines {
            if text(line, "payer")? != "MOVEMENT_PAYER_SOURCE" {
                continue;
            }
            let money = Money::accept(line.get("amount")?.clone()).ok()?;
            let units = Some(money.minor_units()).filter(|units| *units >= 0)?;
            if money.currency() != currency {
                return None;
            }
            let is_tax = line.get("tax").and_then(Value::as_bool) == Some(true);
            let sum = if is_tax { &mut tax } else { &mut fee };
            *sum = sum.checked_add(units)?;
        }
        Some((fee, tax))
    }

    /// Kind in small letters and reference of a side.
    pub(crate) fn end(&self, name: &str) -> Option<(String, String)> {
        let side = self.0.get(name)?;
        let kind = text(side, "kind")?;
        let kind = kind.strip_prefix("MOVEMENT_ENDPOINT_KIND_")?.to_lowercase();
        Some((kind, text(side, "reference")?))
    }

    /// The offer in the words of the modules: a plain word where the engine names a value of a
    /// list, and `version` as the name of the version of the content.
    pub(crate) fn in_words(&self, version: &str) -> Option<Value> {
        let mut whole = Value::Object(self.0.clone());
        let word = |value: &mut Value, prefix: &str| {
            let word = value.as_str()?.strip_prefix(prefix)?.to_lowercase();
            *value = word.into();
            Some(())
        };
        let level = "MOVEMENT_APPROVAL_LEVEL_";
        word(whole.get_mut("approvalLevel")?, level)?;
        if let Some(charges) = whole.get_mut("charges").and_then(Value::as_array_mut) {
            for charge in charges {
                word(charge.get_mut("payer")?, "MOVEMENT_PAYER_")?;
            }
        }
        if let Some(content) = whole.get_mut("content").and_then(Value::as_object_mut) {
            let named = content.remove("v")?;
            content.insert(version.to_owned(), named);
        }
        let fields = whole.as_object_mut()?;
        for own in ["source", "destination", "amountMode"] {
            fields.remove(own);
        }
        Some(whole)
    }

    /// Whether the offer is the one that was asked for: type, both sides and amount.
    fn answers(&self, asked: &QuoteBody<'_>) -> bool {
        let same = |name: &str, (kind, reference): End<'_>| {
            self.end(name) == Some((kind.to_lowercase(), reference.to_owned()))
        };
        self.text("movementType").as_deref() == Some(asked.movement_type)
            && same("source", asked.source)
            && same("destination", asked.destination)
            && self.money("amount") == Some(asked.amount)
            && self.id().is_some()
    }
}

/// How a movement is found.
#[derive(Clone, Copy)]
pub(crate) enum Look<'a> {
    Quote(&'a str),
    Key(&'a str),
}

/// How a movement stands. The words are those of the contract in capitals.
pub(crate) struct Standing {
    pub(crate) movement: String,
    pub(crate) state: String,
    pub(crate) reason: Option<String>,
}

impl Standing {
    fn of(value: &Value) -> Option<Self> {
        Some(Self {
            movement: text(value, "movementId")?,
            state: text(value, "state")?
                .strip_prefix("MOVEMENT_STATE_")?
                .to_owned(),
            reason: text(value, "reason"),
        })
    }

    /// `Some(true)` for done, `Some(false)` for certainly not done, nothing while it is open.
    pub(crate) fn ended(&self) -> Option<bool> {
        match self.state.as_str() {
            "COMPLETED" => Some(true),
            "REFUSED" | "FAILED" | "CANCELLED" | "EXPIRED" => Some(false),
            _ => None,
        }
    }
}

/// A standing order for a mandate.
pub(crate) struct MandateBody<'a> {
    pub(crate) mandate: &'a str,
    pub(crate) party: &'a str,
    pub(crate) acting_for: Option<&'a str>,
    /// Who gets the money.
    pub(crate) destination: End<'a>,
    /// What a program may do, as the engine reads it.
    pub(crate) program: Option<Value>,
    pub(crate) most: Money,
    /// The word of the rhythm, such as `MONTHLY`.
    pub(crate) rhythm: &'a str,
    pub(crate) executions: Option<u32>,
    pub(crate) last_day: Option<&'a str>,
    /// The proof of the person as the request brought it.
    pub(crate) confirmation: Value,
    pub(crate) replaces: Option<&'a str>,
}

impl Net {
    pub(crate) async fn quote(
        &self,
        key: &UuidText,
        asked: &QuoteBody<'_>,
    ) -> Result<Quoted, NotDone> {
        let mut body = json!({"movementType": asked.movement_type,
            "source": end(asked.source), "destination": end(asked.destination),
            "amountMode": "MOVEMENT_AMOUNT_MODE_SEND", "amount": asked.amount.write()});
        let fields = body.as_object_mut().ok_or(NotDone::NotSent)?;
        if asked.service_step {
            fields.insert("serviceStep".to_owned(), true.into());
        }
        if let Some(reference) = asked.reference {
            fields.insert("structuredReference".to_owned(), reference.into());
        }
        if let Some((mandate, execution)) = asked.mandate {
            let mut used = json!({"mandateId": mandate, "execution": execution});
            if let (Some(order), Some(used)) = (asked.order, used.as_object_mut()) {
                used.insert("order".to_owned(), order.clone());
            }
            fields.insert("mandate".to_owned(), used);
        }
        if let Some((parent, relation)) = asked.parent {
            fields.insert("parentId".to_owned(), parent.into());
            let relation = format!("MOVEMENT_RELATION_{relation}");
            fields.insert("relation".to_owned(), relation.into());
        }
        for (name, at) in [
            ("counter", &asked.counter),
            ("counterReceiver", &asked.counter_receiver),
        ] {
            if let Some(at) = at {
                fields.insert(name.to_owned(), at.write());
            }
        }
        let asking = async {
            if asked.own {
                return Ok(());
            }
            self.may_begin().await
        };
        // An offer that nobody gets to see does nothing, so both are asked at once.
        let (begins, answer) = tokio::join!(asking, self.act(QUOTE, key, body));
        begins?;
        let mut answer = answer?;
        let Some(Value::Object(fields)) = answer.get_mut("quote").map(Value::take) else {
            return Err(unread());
        };
        let quoted = Quoted(fields);
        quoted.answers(asked).then_some(quoted).ok_or_else(unread)
    }

    /// Hands a quote in with a mandate, a movement type of the module or the software of a
    /// company as its proof.
    pub(crate) async fn submit(
        &self,
        key: &UuidText,
        quote: &str,
        proof: Value,
    ) -> Result<Standing, NotDone> {
        let body = json!({"quoteId": quote, "proofs": [proof]});
        let answer = self.act(SUBMIT, key, body).await?;
        let movement = answer.get("movement").and_then(Standing::of);
        movement.ok_or_else(unread)
    }

    /// Reports what became of a service for which money waits: that so much of it was given,
    /// which frees the rest, or that nothing was. Whether the engine has taken it.
    pub(crate) async fn report_service(
        &self,
        key: &UuidText,
        movement: &str,
        (whole, given): (Money, Option<Money>),
    ) -> Result<bool, NotDone> {
        let (result, amount) = match given {
            Some(given) => ("CAPTURED", given),
            None => ("RELEASED", whole),
        };
        let body = json!({"movementId": movement, "last": true, "amount": amount.write(),
            "result": format!("MOVEMENT_RESULT_{result}")});
        let answer = self.act(REPORT_RESULT, key, body).await?;
        let found = answer.get("standing").and_then(Standing::of);
        let found = found.filter(|found| found.movement == movement);
        // A standing that says something else is not taken for this word.
        Ok(found.ok_or_else(unread)?.ended() == Some(given.is_some()))
    }

    /// The movement, or nothing if there is none and none can follow any more.
    pub(crate) async fn standing(&self, look: Look<'_>) -> Result<Option<Standing>, NotDone> {
        let lookup = match look {
            Look::Quote(id) => json!({"quoteId": id}),
            Look::Key(key) => json!({"key": key}),
        };
        let answer = self.read(GET_STATE, json!({"lookup": lookup})).await?;
        match answer.get("standing") {
            Some(standing) => Standing::of(standing).map(Some).ok_or_else(unread),
            // A default is left out of an answer, so only the word itself says that one may
            // follow.
            None if answer.get("mayFollow").and_then(Value::as_bool) == Some(true) => Err(unread()),
            None => Ok(None),
        }
    }

    /// Gives a mandate and tells whether it is active, with what the engine says about it.
    pub(crate) async fn put_mandate(
        &self,
        key: &UuidText,
        asked: MandateBody<'_>,
    ) -> Result<Mandate, NotDone> {
        self.may_begin().await?;
        // The list of a program names its merchants, and the destination none of them.
        let destination = if asked.program.is_some() {
            json!({"kind": "MOVEMENT_ENDPOINT_KIND_MERCHANT"})
        } else {
            end(asked.destination)
        };
        let mut terms = json!({"destination": destination, "most": asked.most.write(),
            "rhythm": format!("MOVEMENT_RHYTHM_{}", asked.rhythm)});
        let inner = terms.as_object_mut().ok_or(NotDone::NotSent)?;
        if let Some(program) = asked.program {
            inner.insert("program".to_owned(), program);
        }
        if let Some(executions) = asked.executions {
            inner.insert("executions".to_owned(), executions.into());
        }
        if let Some(day) = asked.last_day {
            inner.insert("lastDay".to_owned(), day.into());
        }
        let mut body = json!({"mandateId": asked.mandate, "partyId": asked.party,
            "terms": terms, "confirmation": asked.confirmation});
        let fields = body.as_object_mut().ok_or(NotDone::NotSent)?;
        for (name, value) in [
            ("actingFor", asked.acting_for),
            ("replaces", asked.replaces),
        ] {
            if let Some(value) = value {
                fields.insert(name.to_owned(), value.into());
            }
        }
        let answer = self.act(PUT_MANDATE, key, body).await?;
        let mandate = answer.get("mandate").and_then(Mandate::of);
        let mandate = mandate.ok_or_else(unread)?;
        let same = mandate.id == asked.mandate && mandate.party == asked.party;
        same.then_some(mandate).ok_or_else(unread)
    }

    /// A mandate of the asking module as it is now, or nothing where the engine knows none.
    pub(crate) async fn mandate(&self, mandate: &str) -> Result<Option<Mandate>, NotDone> {
        let answer = match self.read(GET_MANDATE, json!({"mandateId": mandate})).await {
            Ok(answer) => answer,
            Err(fault) if fault.is(4) => return Ok(None),
            Err(fault) => return Err(fault),
        };
        let found = answer.get("mandate").and_then(Mandate::of);
        let found = found.filter(|found| found.id == mandate);
        found.map(Some).ok_or_else(unread)
    }

    pub(crate) async fn end_mandate(&self, key: &UuidText, mandate: &str) -> Result<(), NotDone> {
        let body = json!({"mandateId": mandate});
        let answer = self.act(END_MANDATE, key, body).await?;
        let ended = answer.get("mandate").and_then(Mandate::of);
        let ended = ended.filter(|m| m.id == mandate && !m.active);
        ended.map(|_| ()).ok_or_else(unread)
    }
}

/// A mandate as the engine keeps it.
pub(crate) struct Mandate {
    pub(crate) id: String,
    pub(crate) party: String,
    pub(crate) owner: String,
    pub(crate) active: bool,
    /// Whether it can never be used again.
    pub(crate) ended: bool,
}

impl Mandate {
    fn of(value: &Value) -> Option<Self> {
        let state = text(value, "state")?;
        Some(Self {
            id: text(value, "mandateId")?,
            party: text(value, "partyId")?,
            owner: text(value, "owner")?,
            active: state == "MOVEMENT_MANDATE_STATE_ACTIVE",
            ended: state == "MOVEMENT_MANDATE_STATE_ENDED",
        })
    }
}
