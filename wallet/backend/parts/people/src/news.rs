// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `parties` takes from the events of `consent`: whether a person lets the numbers of an
//! address book be compared (`PTY-080`). `parties` calls no other module, so it keeps a copy.

use std::sync::Arc;

use kit_db::{Cause, Context, DbError};
use kit_events::News;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::PartyId;
use kit_program::news::{Inbox, Taking};
use parties::Parties;
use serde_json::Value;
use standing::Live;

/// The person and whether the consent is in force; nothing for an event about something else.
/// The outer nothing is an event that does not say what it has to.
type Heard = Option<(PartyId, bool)>;

fn heard(kind: &str, data: &Value) -> Option<Heard> {
    let in_force = match kind {
        "consent.given.v1" => true,
        "consent.withdrawn.v1" | "consent.expired.v1" => false,
        _ => return Some(None),
    };
    let word = |key: &str| data.get(key).and_then(Value::as_str);
    if word("purpose")? != "CONSENT_PURPOSE_CONTACTS_MATCHING" {
        return Some(None);
    }
    let party = word("partyId")?.parse().ok()?;
    Some(Some((party, in_force)))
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
                    if let Some((party, in_force)) = heard {
                        let stored = module.note_matching_consent(tx, party, in_force);
                        stored.await.map_err(|_| NotTaken)?;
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

    // Verifies: PTY-080.
    #[test]
    fn only_the_consent_to_compare_numbers_counts_and_its_end_ends_it() {
        let person = "pty_01jv000000e00800000000000a";
        let about = |purpose: &str| json!({"partyId": person, "purpose": format!("CONSENT_PURPOSE_{purpose}")});
        let own = about("CONTACTS_MATCHING");
        let party = person.parse().unwrap();
        for (kind, in_force) in [("given", true), ("withdrawn", false), ("expired", false)] {
            let kind = format!("consent.{kind}.v1");
            assert_eq!(heard(&kind, &own), Some(Some((party, in_force))), "{kind}");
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
