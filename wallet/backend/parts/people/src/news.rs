// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the two modules take from events. `parties` takes from `consent` whether a person lets
//! the numbers of an address book be compared (`PTY-080`) and whether a legal hold lies on a
//! person (`CNS-063`); it calls no other module, so it keeps copies. `consent` takes from
//! `marketplace` that a partner was suspended or ended (`CNS-025`).

use std::sync::Arc;

use consent::ConsentModule;
use kit_contract::Code;
use kit_db::{Cause, Context, DbError};
use kit_events::News;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::PartyId;
use kit_program::news::{Inbox, Taking};
use parties::Parties;
use serde_json::Value;
use standing::Live;

/// What `parties` keeps a copy of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kept {
    Matching(bool),
    Hold(bool),
}

/// The person and what is to be kept; nothing for an event about something else. The outer
/// nothing is an event that does not say what it has to.
type Heard = Option<(PartyId, Kept)>;

fn heard(kind: &str, data: &Value) -> Option<Heard> {
    let word = |key: &str| data.get(key).and_then(Value::as_str);
    let held = match kind {
        "consent.holdPlaced.v1" => Some(true),
        "consent.holdLifted.v1" => Some(false),
        _ => None,
    };
    if let Some(held) = held {
        let party = word("partyId")?.parse().ok()?;
        return Some(Some((party, Kept::Hold(held))));
    }
    let in_force = match kind {
        "consent.given.v1" => true,
        "consent.withdrawn.v1" | "consent.expired.v1" => false,
        _ => return Some(None),
    };
    if word("purpose")? != "CONSENT_PURPOSE_CONTACTS_MATCHING" {
        return Some(None);
    }
    let party = word("partyId")?.parse().ok()?;
    Some(Some((party, Kept::Matching(in_force))))
}

/// The copy is not stored; the event comes again.
struct NotTaken;

impl From<DbError> for NotTaken {
    fn from(_: DbError) -> Self {
        Self
    }
}

pub(crate) struct ToParties(pub(crate) Arc<Live<Parties>>);

impl Inbox for ToParties {
    fn take<'a>(&'a self, ctx: &'a mut Context, news: &'a News) -> Taking<'a> {
        Box::pin(async move {
            let (kind, data) = news.content();
            let Some(heard) = heard(kind, data) else {
                return false;
            };
            let module = &self.0.now();
            Boundaries::default().step_boundary(Boundary::new(
                "parties.news",
                "consent",
                Moment::BeforeChange,
            ));
            let cause = Cause::event("party.TakeEvent");
            let noted = kit_events::receive(ctx, parties::Storage, news, cause, |tx| {
                Box::pin(async move {
                    match heard {
                        Some((party, Kept::Matching(in_force))) => {
                            let stored = module.note_matching_consent(tx, party, in_force);
                            stored.await.map_err(|_| NotTaken)?;
                        }
                        Some((party, Kept::Hold(held))) => {
                            let stored = module.note_legal_hold(tx, party, held);
                            stored.await.map_err(|_| NotTaken)?;
                        }
                        None => {}
                    }
                    Ok::<_, NotTaken>(())
                })
            });
            noted.await.is_ok()
        })
    }
}

type Partner = Option<Code>;

/// The partner that no longer may receive data; nothing for an event about something else.
/// The outer nothing is an event that does not say what it has to.
fn ended_partner(kind: &str, data: &Value) -> Option<Partner> {
    if kind != "market.partnerStatusChanged.v1" {
        return Some(None);
    }
    let word = |key: &str| data.get(key).and_then(Value::as_str);
    match word("state")? {
        "MARKET_PARTNER_STATE_SUSPENDED" | "MARKET_PARTNER_STATE_ENDED" => {
            Code::parse(word("partnerId")?).ok().map(Some)
        }
        _ => Some(None),
    }
}

pub(crate) struct ToConsent(pub(crate) Arc<ConsentModule>);

impl Inbox for ToConsent {
    fn take<'a>(&'a self, ctx: &'a mut Context, news: &'a News) -> Taking<'a> {
        Box::pin(async move {
            let (kind, data) = news.content();
            let Some(partner) = ended_partner(kind, data) else {
                return false;
            };
            let module = &self.0;
            Boundaries::default().step_boundary(Boundary::new(
                "consent.news",
                "partner",
                Moment::BeforeChange,
            ));
            let partner = partner.as_ref();
            let cause = Cause::event("consent.TakeEvent");
            let noted = kit_events::receive(ctx, consent::Storage, news, cause, |tx| {
                Box::pin(async move {
                    if let Some(partner) = partner {
                        let ended = module.end_receiver(tx, partner).await;
                        ended.map_err(|_| NotTaken)?;
                    }
                    Ok::<_, NotTaken>(())
                })
            });
            noted.await.is_ok()
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use serde_json::json;

    use super::heard;

    // Verifies: CNS-063.
    #[test]
    fn a_hold_and_its_end_are_kept_and_one_that_names_nobody_is_not_taken() {
        let person = "pty_01jv000000e00800000000000a";
        let party = person.parse().unwrap();
        let about = json!({"partyId": person, "holdId": "01900000-0000-7000-8000-000000000002"});
        for (kind, held) in [("Placed", true), ("Lifted", false)] {
            let kind = format!("consent.hold{kind}.v1");
            let kept = Some(Some((party, super::Kept::Hold(held))));
            assert_eq!(heard(&kind, &about), kept, "{kind}");
            assert_eq!(heard(&kind, &json!({})), None);
        }
    }

    // Verifies: CNS-025.
    #[test]
    fn a_suspended_or_ended_partner_receives_nothing_more_and_a_restored_one_changes_nothing() {
        let partner = "ptn_01m8qedc00e008000000000001";
        let about = |state: &str| json!({"partnerId": partner, "state": state});
        let kind = "market.partnerStatusChanged.v1";
        for state in ["SUSPENDED", "ENDED"] {
            let data = about(&format!("MARKET_PARTNER_STATE_{state}"));
            let found = super::ended_partner(kind, &data).unwrap().unwrap();
            assert_eq!(found.as_str(), partner);
        }
        let restored = about("MARKET_PARTNER_STATE_ACTIVE");
        assert_eq!(super::ended_partner(kind, &restored), Some(None));
        assert_eq!(super::ended_partner(kind, &json!({})), None);
        assert_eq!(
            super::ended_partner("consent.given.v1", &json!({})),
            Some(None)
        );
    }

    // Verifies: PTY-080.
    #[test]
    fn only_the_consent_to_compare_numbers_counts_and_its_end_ends_it() {
        let person = "pty_01jv000000e00800000000000a";
        let about = |purpose: &str| json!({"partyId": person, "purpose": format!("CONSENT_PURPOSE_{purpose}")});
        let own = about("CONTACTS_MATCHING");
        let party = person.parse().unwrap();
        for (kind, in_force) in [("given", true), ("withdrawn", false), ("expired", false)] {
            let kind = format!("consent.{kind}.v1");
            let kept = Some(Some((party, super::Kept::Matching(in_force))));
            assert_eq!(heard(&kind, &own), kept, "{kind}");
            assert_eq!(heard(&kind, &about("MARKETING")), Some(None), "{kind}");
            // One that does not say who or what for is not taken over.
            assert_eq!(heard(&kind, &json!({"partyId": person})), None);
            let nobody = json!({"purpose": "CONSENT_PURPOSE_CONTACTS_MATCHING"});
            assert_eq!(heard(&kind, &nobody), None);
        }
        assert_eq!(heard("consent.given.v2", &own), Some(None));
        assert_eq!(heard("consent.dataErased.v1", &own), Some(None));
    }
}
