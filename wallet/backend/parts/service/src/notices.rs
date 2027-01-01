// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What an event says to the rules of `messages`: the persons with their roles, and the values
//! for the places of a text (messages.md §15). Only what stands in the tables here gets into a
//! text. An internal reason stays out, because it could tell somebody that they are being
//! watched, and the receiver of a reported payment has no role at all.

use kit_contract::{Code, PersonalText, Wire as _};
use kit_events::News;
use kit_ids::{CalendarDate, Instant, PartyId};
use kit_money::Money;
use messages::{Happening, MessageValue};
use serde_json::Value;

/// A field with a person, and the role by which a rule names this person.
const ROLES: [(&str, &str); 11] = [
    ("partyId", "owner"),
    ("partyIds", "owner"),
    ("agentId", "agent"),
    ("superAgentId", "super_agent"),
    ("payerId", "payer"),
    ("sourcePartyId", "payer"),
    ("targetPartyId", "receiver"),
    ("receiverPartyId", "receiver"),
    ("guarantorPartyId", "guarantor"),
    ("referrerId", "referrer"),
    ("eligiblePartyIds", "approver"),
];

/// The two sides of a relation; the one side can also be an outlet, which nobody tells.
const SIDES: [(&str, &str); 2] = [("fromRef", "holder"), ("toRef", "other")];

/// A field with a person whose name may be shown, and its place.
const NAMES: [(&str, &str); 4] = [
    ("trustedPartyId", "trusted_party"),
    ("payerId", "payer"),
    ("sourcePartyId", "payer"),
    ("targetPartyId", "receiver"),
];

/// Codes and numbers that may be shown, and their place.
const WORDS: [(&str, &str); 9] = [
    ("state", "state"),
    ("newState", "state"),
    ("trackingState", "state"),
    ("answer", "state"),
    ("reasonClass", "reason"),
    ("kind", "kind"),
    ("nextStep", "next_step"),
    ("points", "number"),
    ("threshold", "share"),
];

/// By what the person finds the matter again; the first one that the event has.
const REFERENCES: [&str; 6] = [
    "movementId",
    "number",
    "reportId",
    "applicationId",
    "loanId",
    "requestId",
];

fn snake(key: &str) -> String {
    let mut name = String::new();
    for letter in key.chars() {
        if letter.is_ascii_uppercase() {
            name.push('_');
        }
        name.push(letter.to_ascii_lowercase());
    }
    name
}

fn empty(name: &str) -> Option<MessageValue> {
    Some(MessageValue {
        name: Code::parse(name).ok()?,
        money: None,
        date: None,
        masked_account: None,
        party_id: None,
        text: None,
    })
}

/// A code or a number. The full name of a state (`…_STATE_…`) is no word for a customer.
fn word(value: &Value) -> Option<String> {
    match value {
        Value::Number(number) => Some(number.to_string()),
        Value::String(text) => {
            let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
            (!text.is_empty() && text.bytes().all(plain)).then(|| text.clone())
        }
        _ => None,
    }
}

fn persons(data: &Value) -> Option<Vec<(String, PartyId)>> {
    let mut found = Vec::new();
    for (key, role) in ROLES {
        let ids = match data.get(key) {
            None | Some(Value::Null) => continue,
            Some(Value::Array(all)) => all.as_slice(),
            Some(one) => std::slice::from_ref(one),
        };
        for id in ids {
            found.push((role.to_owned(), PartyId::parse(id.as_str()?).ok()?));
        }
    }
    for (key, role) in SIDES {
        let side = data.get(key).and_then(Value::as_str);
        if let Some(Ok(person)) = side.map(PartyId::parse) {
            found.push((role.to_owned(), person));
        }
    }
    Some(found)
}

fn values(
    news: &News,
    day: &(dyn Fn(Instant) -> Option<CalendarDate> + Send + Sync),
) -> Option<Vec<MessageValue>> {
    let (_, facts) = news.content();
    let mut found: Vec<MessageValue> = Vec::new();
    let mut put = |value: MessageValue| {
        if !found.iter().any(|known| known.name == value.name) {
            found.push(value);
        }
    };
    let text = |name: &str, text: String| {
        let text = Some(PersonalText::new(text));
        Some(MessageValue {
            text,
            ..empty(name)?
        })
    };
    for (key, name) in NAMES.into_iter().chain(SIDES) {
        let party_id = facts.get(key).and_then(Value::as_str);
        if let Some(party_id) = party_id.and_then(|id| PartyId::parse(id).ok()) {
            let party_id = Some(party_id);
            put(MessageValue {
                party_id,
                ..empty(name)?
            });
        }
    }
    for (key, name) in WORDS {
        if let Some(word) = facts.get(key).and_then(word) {
            put(text(name, word)?);
        }
    }
    let reference = REFERENCES.iter().find_map(|key| facts.get(key)?.as_str());
    if let Some(reference) = reference {
        put(text("reference", reference.to_owned())?);
    }
    for (key, value) in facts.as_object()? {
        let name = if key == "amount" {
            "money".to_owned()
        } else {
            snake(key)
        };
        if value.is_object() {
            let money = Money::accept(value.clone()).ok();
            if money.is_some() {
                put(MessageValue {
                    money,
                    ..empty(&name)?
                });
            }
        } else if let Some(text) = value.as_str() {
            let date = CalendarDate::parse(text).ok();
            let date = date.or_else(|| Instant::parse(text).ok().and_then(day));
            if date.is_some() {
                put(MessageValue {
                    date,
                    ..empty(&name)?
                });
            }
        }
    }
    let date = Some(day(news.envelope().time())?);
    put(MessageValue {
        date,
        ..empty("date")?
    });
    Some(found)
}

/// The event as the rules see it; nothing where it cannot be read, so that it comes again and
/// staff is alerted. `day` tells the date of a moment where the customers live.
pub(crate) fn happening(
    news: &News,
    day: &(dyn Fn(Instant) -> Option<CalendarDate> + Send + Sync),
) -> Option<Happening> {
    let (kind, data) = news.content();
    let envelope = news.envelope();
    let mut persons = persons(data)?;
    // The state of a relation comes with the same event, and a relation is no person.
    if kind == "party.statusChanged.v1" {
        let entity = PartyId::parse(data.get("entityId")?.as_str()?);
        persons.extend(entity.ok().map(|party| ("owner".to_owned(), party)));
    }
    // An inspection by the auditors is not told (messages.md §15).
    if data.get("customerVisible") == Some(&Value::Bool(false)) {
        persons.clear();
    }
    Some(Happening {
        id: envelope.id().to_string(),
        event: kind.strip_suffix(".v1")?.to_owned(),
        subject: envelope.subject().to_owned(),
        // `messages` asks for its last digits itself; an event holds none.
        card: data
            .get("cardId")
            .and_then(Value::as_str)
            .and_then(|id| id.parse().ok()),
        at: envelope.time(),
        persons,
        values: values(news, day)?,
    })
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "a test may stop"
    )]

    use kit_events::{Definer, Envelope, Sender};
    use kit_ids::CellId;
    use serde_json::json;

    use super::*;

    const PERSON: &str = "pty_01jv000000e00800000000000a";
    const OTHER: &str = "pty_01jv000000e00800000000000b";
    const CELL: &str = "cel_01m8qedc00e008000000000001";

    /// The test compares what a text would show.
    struct Compared;

    impl kit_class::Purpose for Compared {
        fn name(&self) -> &'static str {
            "test.compare"
        }
    }

    fn told(module: &str, schema: &str, kind: &str, data: &Value) -> Option<Happening> {
        let envelope = json!({
            "specversion": "1.0", "id": "evt_01m8qedc00e008000000000001",
            "type": format!("{schema}.{kind}.v1"), "source": format!("{CELL}/{module}"),
            "subject": PERSON, "time": "2026-12-01T22:30:00.000Z", "sequence": "1",
            "cause": "cau_01m8qedc00e008000000000003",
            "traceparent": "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01",
            "data": data,
        });
        let envelope = Envelope::read(envelope.to_string().as_bytes()).unwrap();
        let definer = [Definer { module, schema }];
        let sender = Sender::new(CellId::parse(CELL).unwrap(), &definer);
        let news = sender.accept(envelope).unwrap();
        // Three hours ahead of the world time.
        let day = |at: Instant| {
            let there = at.unix_millis().checked_add(3 * 3_600_000)?;
            let there = Instant::from_unix_millis(there).ok()?.to_string();
            CalendarDate::parse(there.get(..10)?).ok()
        };
        happening(&news, &day)
    }

    /// The places that an event fills, with what a text would show.
    fn places(happening: &Happening) -> Vec<(String, String)> {
        let shown = |value: &MessageValue| {
            let money = value.money.map(|m| m.minor_units().to_string());
            let date = value.date.map(|d| d.to_string());
            let party = value.party_id.map(|p| p.to_string());
            let text = value.text.as_ref().map(|t| t.reveal_for(&Compared).clone());
            money.or(date).or(party).or(text).unwrap()
        };
        let all = happening.values.iter();
        all.map(|v| (v.name.as_str().to_owned(), shown(v)))
            .collect()
    }

    fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
        let owned = |(a, b): &(&str, &str)| ((*a).to_owned(), (*b).to_owned());
        all.iter().map(owned).collect()
    }

    // Verifies: MSG-001, MSG-005.
    #[test]
    fn an_event_names_its_person_and_fills_the_places() {
        let data = json!({"loanId": "lon_1", "partyId": PERSON, "arrearsClass": "late",
            "amount": {"currencyCode": "ETB", "minorUnits": "12500"}});
        let told = told("lending", "lending", "overdue", &data).unwrap();
        assert_eq!(told.event, "lending.overdue");
        let owner = PartyId::parse(PERSON).unwrap();
        assert_eq!(told.persons, [("owner".to_owned(), owner)]);
        // It is already the next day where the customer lives.
        let expected = [
            ("reference", "lon_1"),
            ("money", "12500"),
            ("date", "2026-12-02"),
        ];
        assert_eq!(places(&told), pairs(&expected));
    }

    // Verifies: MSG-005.
    #[test]
    fn a_date_of_the_event_goes_before_the_day_on_which_it_was_told() {
        let data = json!({"loanId": "lon_1", "partyId": PERSON, "date": "2027-01-15",
            "amount": {"currencyCode": "ETB", "minorUnits": "1"}});
        let told = told("lending", "lending", "instalmentDue", &data).unwrap();
        assert!(places(&told).contains(&("date".to_owned(), "2027-01-15".to_owned())));
        assert_eq!(
            told.values
                .iter()
                .filter(|v| v.name.as_str() == "date")
                .count(),
            1
        );
    }

    // Verifies: MSG-001. Nobody learns from a message that they are watched or reported.
    #[test]
    fn an_internal_reason_and_a_reported_person_stay_out() {
        let data = json!({"reportId": "frd_1", "partyId": PERSON, "payeePartyId": OTHER,
            "kind": "TRUST_REPORT_KIND_SCAM", "movementIds": []});
        let report = told("trust", "trust", "fraudReported", &data).unwrap();
        assert_eq!(report.persons.len(), 1);
        assert_eq!(
            places(&report),
            pairs(&[("reference", "frd_1"), ("date", "2026-12-02")])
        );

        let data = json!({"entityId": PERSON, "oldState": "active", "newState": "restricted",
            "reasonCode": "sanctions_match"});
        let state = told("parties", "party", "statusChanged", &data).unwrap();
        assert_eq!(state.persons.len(), 1);
        assert_eq!(
            places(&state),
            pairs(&[("state", "restricted"), ("date", "2026-12-02")])
        );
    }

    // Verifies: MSG-001.
    #[test]
    fn a_relation_an_audit_and_a_broken_person_reach_nobody() {
        let data = json!({"entityId": "rel_01jv000000e00800000000000c", "newState": "ended"});
        let relation = told("parties", "party", "statusChanged", &data).unwrap();
        assert_eq!(relation.persons, []);

        let mut data = json!({"partyId": PERSON, "roleCode": "support", "reasonCode": "audit",
            "customerVisible": false});
        let audit = told("operations", "ops", "customerOpened", &data).unwrap();
        assert_eq!(audit.persons, []);
        data["customerVisible"] = true.into();
        let seen = told("operations", "ops", "customerOpened", &data).unwrap();
        assert_eq!(seen.persons.len(), 1);

        data["partyId"] = "somebody".into();
        assert!(told("operations", "ops", "customerOpened", &data).is_none());
    }

    // Verifies: MSG-005, CRD-043.
    #[test]
    fn an_event_of_a_card_names_the_holder_and_the_card() {
        let card = "crd_01jv000000e00800000000000m";
        let data = json!({"cardId": card, "partyId": PERSON, "reason": "not_me",
            "state": "CARD_STATE_BLOCKED"});
        let told = told("cards", "card", "blocked", &data).unwrap();
        assert_eq!(told.persons.len(), 1);
        assert_eq!(told.card.map(|c| c.to_string()).as_deref(), Some(card));
        // Why it was blocked is for staff; the digits come from `cards` alone.
        assert_eq!(places(&told), pairs(&[("date", "2026-12-02")]));
    }

    // Verifies: MSG-001, SAV-045.
    #[test]
    fn every_member_of_a_group_is_told() {
        let other = "pty_01jv000000e00800000000000g";
        let data = json!({"groupId": "sgr_01jv000000e00800000000000m", "partyIds": [PERSON, other],
            "voteId": "00000000-0000-4000-8000-000000000001"});
        let told = told("savings", "savings", "groupVoteOpened", &data).unwrap();
        let persons: Vec<String> = told.persons.iter().map(|(_, id)| id.to_string()).collect();
        assert_eq!(persons, [PERSON, other]);
        assert!(told.persons.iter().all(|(role, _)| role == "owner"));
    }

    // Verifies: MSG-001, PTY-033.
    #[test]
    fn both_persons_of_a_relation_are_told_and_an_outlet_is_not() {
        let other = "pty_01jv000000e00800000000000g";
        let roles = |to: &str| {
            let data = json!({"relationId": "rel_01jv000000e00800000000000b", "fromRef": PERSON,
                "toRef": to, "kind": "PARTY_RELATION_KIND_ACTS_FOR"});
            let told = told("parties", "party", "relationAdded", &data).unwrap();
            let roles = told.persons.iter().map(|(role, id)| format!("{role} {id}"));
            roles.collect::<Vec<_>>()
        };
        let holder = format!("holder {PERSON}");
        assert_eq!(roles(other), [holder.clone(), format!("other {other}")]);
        assert_eq!(roles("agt_01jv000000e00800000000000g"), [holder]);
    }

    // Verifies: MSG-001.
    #[test]
    fn everybody_who_may_approve_is_told() {
        let data = json!({"eligiblePartyIds": [PERSON, OTHER], "number": 3,
            "deadline": "2026-12-05T09:00:00.000Z",
            "total": {"currencyCode": "ETB", "minorUnits": "9"}});
        let told = told("business", "business", "approvalNeeded", &data).unwrap();
        let roles: Vec<_> = told.persons.iter().map(|(role, _)| role.as_str()).collect();
        assert_eq!(roles, ["approver", "approver"]);
        let expected = pairs(&[("total", "9"), ("deadline", "2026-12-05")]);
        assert!(expected.iter().all(|one| places(&told).contains(one)));
    }
}
