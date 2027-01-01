// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events that fill the operational data sets of the reports (`RPT-005`, `RPT-007`). A fact
//! carries codes and amounts; it names no person, because none of these data sets has a field
//! for one. A data set belongs to the one module that fills it whole, and it is complete up to
//! the time up to which that module has delivered.

use std::sync::Arc;

use kit_contract::{Module, Wire as _};
use kit_db::Context;
use kit_events::{Envelope, News};
use kit_ids::{CalendarDate, Instant};
use kit_money::Money;
use kit_program::news::{Inbox, Taking};
use reporting::{Applied, Fact, ReportModule};
use serde_json::Value;
use standing::{House, Live};

/// The data sets that the events of a module fill whole.
fn filled(by: Module) -> &'static [&'static str] {
    match by {
        Module::Parties => &["customers"],
        Module::Support => &["complaints", "disputes"],
        Module::Trust => &["fraud"],
        Module::Risk => &[
            "risk_decisions",
            "risk_items",
            "screening",
            "rating_changes",
            "alerts",
        ],
        Module::Operations => &["queues"],
        Module::Marketplace => &["points"],
        _ => &[],
    }
}

/// What the event says; a word that is missing makes it come again.
struct Said<'a> {
    data: &'a Value,
    /// The event, and its number among those of its subject.
    event: (String, i64),
    day: String,
}

impl<'a> Said<'a> {
    fn of(envelope: &Envelope, data: &'a Value, day: CalendarDate) -> Self {
        let event = (envelope.id().to_string(), envelope.sequence());
        let day = day.to_string();
        Self { data, event, day }
    }

    fn word(&self, key: &str) -> Option<&'a str> {
        self.data.get(key)?.as_str()
    }

    /// A word of a closed list without the name of the list.
    fn code(&self, key: &str, list: &str) -> Option<String> {
        Some(self.word(key)?.strip_prefix(list)?.to_ascii_lowercase())
    }

    /// A thing that is counted once, with its newest state.
    fn thing(&self, data_set: &'static str, id: &str, category: String) -> Option<Fact> {
        Some(Fact {
            data_set,
            record_key: self.word(id)?.to_owned(),
            version: self.event.1,
            business_date: self.day.clone(),
            category,
            amount: None,
            party_id: None,
            detail: None,
        })
    }

    /// Something that happened. The event itself is the record, so that no person is named.
    fn happened(&self, data_set: &'static str, category: String) -> Fact {
        Fact {
            data_set,
            record_key: self.event.0.clone(),
            version: 1,
            business_date: self.day.clone(),
            category,
            amount: None,
            party_id: None,
            detail: None,
        }
    }

    fn with_amount(&self, mut fact: Fact) -> Option<Fact> {
        fact.amount = Some(Money::accept(self.data.get("amount")?.clone()).ok()?);
        Some(fact)
    }
}

/// The records of one event; none for an event that fills nothing.
fn facts(kind: &str, said: &Said<'_>) -> Option<Vec<Fact>> {
    let complaint = |state: String| said.thing("complaints", "complaintId", state);
    let dispute = |state: String| said.with_amount(said.thing("disputes", "disputeId", state)?);
    let fact = match kind {
        "party.created.v1" => {
            let kind = said.code("kind", "PARTY_KIND_")?;
            said.happened("customers", format!("registered_{kind}"))
        }
        "party.levelChanged.v1" => {
            said.happened("customers", said.code("newLevel", "PARTY_LEVEL_")?)
        }
        "party.statusChanged.v1" => {
            // A relation changes its state too, and it is no customer.
            if !said.word("entityId")?.starts_with("pty_") {
                return Some(Vec::new());
            }
            let state = said.word("newState")?;
            said.happened("customers", format!("state_{state}"))
        }
        "support.complaintReceived.v1" => complaint("received".to_owned())?,
        "support.complaintDelayed.v1" => complaint("delayed".to_owned())?,
        "support.complaintEscalated.v1" => complaint("escalated".to_owned())?,
        "support.complaintAnswered.v1" => complaint(said.code("outcome", "SUPPORT_OUTCOME_")?)?,
        "support.disputeOpened.v1" => dispute(format!("opened_{}", said.word("kind")?))?,
        "support.disputeDecided.v1" => dispute(format!(
            "decided_{}",
            said.code("result", "SUPPORT_RESULT_")?
        ))?,
        "trust.fraudReported.v1" => {
            let kind = said.code("kind", "TRUST_REPORT_KIND_")?;
            said.thing("fraud", "reportId", kind)?
        }
        "risk.decisionTaken.v1" => {
            let kind = said.code("kind", "RISK_DECISION_KIND_")?;
            let decision = said.code("decision", "RISK_OUTCOME_")?;
            said.thing("risk_decisions", "decisionId", format!("{kind}_{decision}"))?
        }
        "risk.caseOpened.v1" => {
            let queue = said.code("queue", "RISK_QUEUE_")?;
            said.thing("risk_items", "caseId", format!("open_{queue}"))?
        }
        "risk.caseClosed.v1" => return closed(said),
        "risk.partyRatingChanged.v1" => {
            let rating = said.code("rating", "RISK_RATING_")?;
            let state = said.code("state", "RISK_RATING_STATE_")?;
            said.happened("rating_changes", format!("{rating}_{state}"))
        }
        "risk.alertRaised.v1" => said.thing("alerts", "alertId", said.word("pack")?.to_owned())?,
        "ops.itemDecided.v1" => {
            let kind = said.word("kind")?;
            said.thing("queues", "itemId", format!("{kind}_decided"))?
        }
        "ops.itemOverdue.v1" => {
            let kind = said.word("kind")?;
            said.thing("queues", "itemId", format!("{kind}_overdue"))?
        }
        "market.pointsEarned.v1" => said.happened("points", "earned".to_owned()),
        "market.pointsRedeemed.v1" => said.happened("points", "redeemed".to_owned()),
        "market.benefitGranted.v1" => said.happened("points", "offer_used".to_owned()),
        _ => return Some(Vec::new()),
    };
    Some(vec![fact])
}

/// A case of the restricted kinds says neither its kind nor its result, and the report does not
/// either: nobody reads from it that a suspicion was reported (`RPT-042`).
fn closed(said: &Said<'_>) -> Option<Vec<Fact>> {
    let Some(result) = said.code("result", "RISK_CASE_RESULT_") else {
        let item = said.thing("risk_items", "caseId", "closed".to_owned())?;
        return Some(vec![item]);
    };
    let item = said.thing("risk_items", "caseId", format!("closed_{result}"))?;
    let hit = match (said.word("kind"), &*result) {
        (Some("RISK_CASE_KIND_SCREENING"), "match") => Some("true_hit"),
        (Some("RISK_CASE_KIND_SCREENING"), "no_match") => Some("false_hit"),
        _ => None,
    };
    let hit = hit.map(|hit| said.thing("screening", "caseId", hit.to_owned()));
    Some([Some(item), hit.flatten()].into_iter().flatten().collect())
}

/// The reports as a receiver: of the end of a person's data first, then of everything above.
pub(crate) struct Feeds {
    pub(crate) module: Arc<ReportModule>,
    pub(crate) house: Arc<Live<House>>,
    /// The erasure of a person, which has an inbox of its own.
    pub(crate) erased: Arc<dyn Inbox>,
}

impl Inbox for Feeds {
    fn take<'a>(&'a self, ctx: &'a mut Context, news: &'a News) -> Taking<'a> {
        Box::pin(async move {
            let (kind, data) = news.content();
            let day = self.house.now().now(news.envelope().time()).0;
            let Some(facts) = facts(kind, &Said::of(news.envelope(), data, day)) else {
                return false;
            };
            for fact in &facts {
                // A repeat is old and changes nothing; a conflict has told staff.
                match self.module.take(ctx, fact).await {
                    Ok(Applied::Applied | Applied::Old | Applied::Conflict) => {}
                    Ok(Applied::Refused) | Err(_) => return false,
                }
            }
            self.erased.take(ctx, news).await
        })
    }

    fn complete<'a>(&'a self, ctx: &'a mut Context, from: Module, at: Instant) -> Taking<'a> {
        Box::pin(async move {
            let mut all = true;
            for set in filled(from) {
                all &= self.module.covered(ctx, set, at).await.is_ok();
            }
            all
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    /// The sample of an event as its module registers it, and what the reports make of it.
    fn of(module: &str, event: &str, change: impl FnOnce(&mut Value)) -> Option<Vec<Fact>> {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../registers/samples");
        let text = std::fs::read_to_string(format!("{root}/{module}/{event}.json")).unwrap();
        let sample: Value = serde_json::from_str(&text).unwrap();
        let mut data = sample.get("data").unwrap().clone();
        change(&mut data);
        let said = Said {
            data: &data,
            event: ("evt_1".to_owned(), 7),
            day: "2026-12-01".to_owned(),
        };
        facts(sample.get("type").unwrap().as_str().unwrap(), &said)
    }

    const ALL: [(Module, &str, &[&str]); 7] = [
        (
            Module::Parties,
            "parties",
            &["created", "levelChanged", "statusChanged"],
        ),
        (
            Module::Support,
            "support",
            &[
                "complaintReceived",
                "complaintDelayed",
                "complaintAnswered",
                "complaintEscalated",
                "disputeOpened",
                "disputeDecided",
            ],
        ),
        (Module::Trust, "trust", &["fraudReported"]),
        (
            Module::Risk,
            "risk",
            &[
                "decisionTaken",
                "caseOpened",
                "caseClosed",
                "partyRatingChanged",
                "alertRaised",
            ],
        ),
        (
            Module::Operations,
            "operations",
            &["itemDecided", "itemOverdue"],
        ),
        (
            Module::Marketplace,
            "marketplace",
            &["pointsEarned", "pointsRedeemed", "benefitGranted"],
        ),
        (Module::Movement, "movement", &["completed"]),
    ];

    // Verifies: RPT-005, RPT-007, RPT-056.
    #[test]
    fn each_sample_fills_a_data_set_of_its_module_and_names_no_person() {
        for (module, folder, events) in ALL {
            for event in events {
                let facts = of(folder, event, |_| ()).unwrap();
                assert_eq!(facts.is_empty(), module == Module::Movement, "{event}");
                for fact in facts {
                    assert!(filled(module).contains(&fact.data_set), "{event}");
                    let set = reporting::DATA_SETS
                        .iter()
                        .find(|s| s.code == fact.data_set);
                    assert!(!set.unwrap().financial, "{event}");
                    let code = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
                    assert!(fact.category.chars().all(code), "{}", fact.category);
                    assert!(fact.party_id.is_none() && !fact.record_key.starts_with("pty_"));
                }
            }
        }
    }

    // Verifies: RPT-042, RPT-007.
    #[test]
    fn a_restricted_case_says_nothing_of_its_result_and_a_hit_is_counted_as_it_ended() {
        let bare = |data: &mut Value| {
            let data = data.as_object_mut().unwrap();
            data.remove("kind");
            data.remove("result");
        };
        let facts = of("risk", "caseClosed", bare).unwrap();
        let sets: Vec<_> = facts.iter().map(|f| (f.data_set, &*f.category)).collect();
        assert_eq!(sets, [("risk_items", "closed")]);
        let hit = |data: &mut Value| {
            let data = data.as_object_mut().unwrap();
            data.insert("kind".to_owned(), "RISK_CASE_KIND_SCREENING".into());
            data.insert("result".to_owned(), "RISK_CASE_RESULT_NO_MATCH".into());
        };
        let facts = of("risk", "caseClosed", hit).unwrap();
        let sets: Vec<_> = facts.iter().map(|f| (f.data_set, &*f.category)).collect();
        assert_eq!(
            sets,
            [
                ("risk_items", "closed_no_match"),
                ("screening", "false_hit")
            ]
        );
        // An event without what it has to say is not taken over.
        let broken = |data: &mut Value| {
            data.as_object_mut().unwrap().remove("caseId");
        };
        assert!(of("risk", "caseClosed", broken).is_none());
    }
}
