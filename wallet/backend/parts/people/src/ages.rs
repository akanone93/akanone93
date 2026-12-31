// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `consent` has to know of a person before it takes a call: whether they are of age, and
//! who their guardians are (`CNS-073`). It is asked of `parties` before the transaction of the
//! call begins, because nobody is asked in one (`ARC-024`). What cannot be told stays unknown,
//! and `consent` refuses.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use consent::{ConsentModule, Person};
use kit_contract::{Body, Call, Caller, Door, Halted, Module, Operation, Principal, Value};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::{CalendarDate, Clock as _, Instant, PartyId, SystemClock};
use kit_program::ask::{Asking, Called};
use serde_json::json;
use standing::Live;

use crate::chosen::Known;

/// The longest time of one question.
const TIME: Duration = Duration::from_secs(5);
/// Wards that one run of the job asks about; `parties` opens only so many values in a minute.
const WARDS: u8 = 20;
/// Relations in one answer. A person with more is not known.
const MOST: u32 = 100;
const GET: Called = Called {
    name: "party.Get",
    of: Module::Parties,
    acts: false,
};
const RELATIONS: Called = Called {
    name: "party.ListRelations",
    of: Module::Parties,
    acts: false,
};

/// The persons that the call or the run of the job in hand is about, as far as they are known.
pub(crate) type Found = Arc<Mutex<BTreeMap<PartyId, Person>>>;

/// The way to `parties`.
pub(crate) struct Ages {
    pub(crate) asking: Asking,
    pub(crate) known: Arc<Live<Known>>,
    /// Up to whom the job has asked, and on which day.
    pub(crate) round: Mutex<Round>,
}

/// One look at every ward on one day of the institution.
#[derive(Default)]
pub(crate) struct Round {
    day: Option<CalendarDate>,
    /// The last one that was asked about; empty before the first.
    after: String,
    over: bool,
}

impl Round {
    /// After whom the look goes on today; nothing once everybody was looked at. A birthday
    /// begins with a day, so that one round a day is enough.
    fn next(&mut self, today: CalendarDate) -> Option<String> {
        if self.day != Some(today) {
            *self = Self {
                day: Some(today),
                ..Self::default()
            };
        }
        (!self.over).then(|| self.after.clone())
    }

    /// Notes who was asked last; a page that was not full was the end.
    fn went(&mut self, page: &[String]) {
        self.over = page.len() < usize::from(WARDS);
        self.after = page.last().cloned().unwrap_or_default();
    }
}

fn birth(party: PartyId) -> Value {
    json!({"partyId": party.to_string(), "purpose": "guardian_consent",
        "fields": ["date_of_birth"]})
}

fn relations(party: PartyId) -> Value {
    json!({"entityRef": party.to_string(), "state": "PARTY_RELATION_STATE_ACTIVE",
        "pageSize": MOST})
}

/// The last day on which the person can have been born.
fn born(answer: &Value) -> Option<CalendarDate> {
    let data = answer.get("data")?;
    let day = data.get("dateOfBirth")?.as_str()?;
    let given = CalendarDate::parse(day).ok()?.to_string();
    let last = match data.get("birthDatePrecision").and_then(Value::as_str)? {
        "PARTY_BIRTH_DATE_PRECISION_DAY" => given,
        "PARTY_BIRTH_DATE_PRECISION_MONTH" => {
            let month = given.get(..7)?;
            let days = ["31", "30", "29", "28"].into_iter();
            let mut days = days.map(|day| format!("{month}-{day}"));
            days.find(|day| CalendarDate::parse(day).is_ok())?
        }
        "PARTY_BIRTH_DATE_PRECISION_YEAR" => format!("{}-12-31", given.get(..4)?),
        _ => return None,
    };
    CalendarDate::parse(&last).ok()
}

/// Whether somebody born on this day has reached the age. A birthday that a year lacks is the
/// day before it, as `parties` counts.
fn of_age(born: CalendarDate, age: u8, today: CalendarDate) -> Option<bool> {
    let born = born.to_string();
    let (year, rest) = born.split_at_checked(4)?;
    let year = year.parse::<u16>().ok()?.checked_add(u16::from(age))?;
    let day = CalendarDate::parse(&format!("{year:04}{rest}"));
    let day = day.or_else(|_| CalendarDate::parse(&format!("{year:04}-02-28")));
    Some(day.ok()? <= today)
}

/// The guardians in this list whose care holds now; nothing if the list is not whole.
fn guardians(answer: &Value, ward: PartyId, now: Instant) -> Option<Vec<PartyId>> {
    if answer.get("nextPageToken").is_some_and(|t| !t.is_null()) {
        return None;
    }
    let text = |one: &Value, name: &str| one.get(name).and_then(Value::as_str).map(str::to_owned);
    let ward = ward.to_string();
    let mut found = Vec::new();
    for one in answer.get("relations")?.as_array()? {
        let kind = text(one, "kind")?;
        if kind != "PARTY_RELATION_KIND_GUARDIAN_OF" || text(one, "toRef")? != ward {
            continue;
        }
        let begun = Instant::parse(&text(one, "validFrom")?).ok()? <= now;
        let over = match text(one, "validTo") {
            Some(end) => Instant::parse(&end).ok()? <= now,
            None => false,
        };
        if begun && !over && text(one, "state")? == "PARTY_RELATION_STATE_ACTIVE" {
            found.push(text(one, "fromRef")?.parse().ok()?);
        }
    }
    Some(found)
}

/// The person whom the module has to know for this call; nobody if it needs no age.
fn about(principal: &Principal, operation: &str, request: &Value) -> Option<PartyId> {
    let party = |name: &str| request.get(name)?.as_str()?.parse::<PartyId>().ok();
    let accepts = matches!(
        request.get("purpose").and_then(Value::as_str),
        Some("CONSENT_PURPOSE_TERMS" | "CONSENT_PURPOSE_PRIVACY_NOTICE")
    );
    let asked = party(match operation {
        "PlaceHold" => "subjectRef",
        _ => "partyId",
    })?;
    let customer = principal.caller() == Caller::Customer;
    let for_another = customer && principal.party() != Some(asked);
    let needed = for_another || operation == "PlaceHold" || (operation == "Give" && !accepts);
    needed.then_some(asked)
}

impl Ages {
    async fn ask(&self, called: Called, request: Value) -> Option<Value> {
        let answer = self.asking.call(called, None, &request, TIME);
        answer.await.ok()
    }

    async fn guardians(&self, party: PartyId) -> Option<Vec<PartyId>> {
        let answer = self.ask(RELATIONS, relations(party)).await?;
        guardians(&answer, party, SystemClock.now())
    }

    async fn is_grown(&self, party: PartyId, age: u8, today: CalendarDate) -> Option<bool> {
        let born = born(&self.ask(GET, birth(party)).await?)?;
        of_age(born, age, today)
    }

    /// Asks about the next wards, so that the job ends what a guardian has given for a person
    /// who is of age now (`CNS-074`). A page without any answer is asked again; one person
    /// without an answer, such as one who is erased, does not hold up the others.
    pub(crate) async fn wards(
        &self,
        ctx: &mut Context,
        module: &ConsentModule,
        found: &Found,
    ) -> Result<(), GeneralError> {
        found.lock().unwrap_or_else(PoisonError::into_inner).clear();
        let Some((age, today)) = self.known.now().majority(SystemClock.now()) else {
            return Ok(());
        };
        let round = || self.round.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(after) = round().next(today) else {
            return Ok(());
        };
        let most = u32::from(WARDS);
        let page = module.wards(ctx, &after, most).await?;
        let mut answered = page.is_empty();
        for party in page.iter().filter_map(|party| party.parse().ok()) {
            let grown = self.is_grown(party, age, today).await;
            answered |= grown.is_some();
            if grown == Some(true) {
                let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
                found.insert(party, Person::Adult);
            }
        }
        if answered {
            round().went(&page);
        }
        Ok(())
    }

    /// What `parties` says of this person. A customer who is no guardian of another person
    /// causes no look at that person's date of birth.
    async fn person(&self, principal: &Principal, party: PartyId) -> Option<Person> {
        let (age, today) = self.known.now().majority(SystemClock.now())?;
        let own = principal.party() == Some(party);
        let mut known = None;
        if principal.caller() == Caller::Customer && !own {
            let all = self.guardians(party).await?;
            all.contains(&principal.party()?).then_some(())?;
            known = Some(all);
        }
        if self.is_grown(party, age, today).await? {
            return Some(Person::Adult);
        }
        let guardians = match known {
            Some(all) => all,
            None => self.guardians(party).await?,
        };
        Some(Person::Minor(guardians))
    }
}

/// The door of `consent` for one call.
pub(crate) struct Knowing<D> {
    pub(crate) door: D,
    pub(crate) ages: Arc<Ages>,
    pub(crate) found: Found,
}

impl<D: Door> Door for Knowing<D> {
    fn operations(&self) -> &'static [Operation] {
        self.door.operations()
    }

    fn records_itself(&self, operation: &Operation) -> bool {
        self.door.records_itself(operation)
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        let request = request.into_value();
        let principal = call.principal();
        if let Some(party) = about(principal, operation, &request)
            && let Some(person) = Box::pin(self.ages.person(principal, party)).await
        {
            let mut found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
            found.insert(party, person);
        }
        self.door.call(call, operation, Body::new(request)).await
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use kit_contract::{Module, Wire as _};

    use super::*;

    const WARD: &str = "pty_01jv000000e00800000000000a";
    const GUARDIAN: &str = "pty_01jv000000e00800000000000b";

    fn day(text: &str) -> CalendarDate {
        CalendarDate::parse(text).unwrap()
    }

    // Verifies: ARC-004.
    #[test]
    fn the_questions_are_operations_of_their_owner() {
        for called in [GET, RELATIONS] {
            let mut all = parties::OPERATIONS.iter();
            let declared = all.find(|o| o.full_name == called.name).unwrap();
            assert!(!declared.changes());
        }
        let ward = WARD.parse().unwrap();
        parties::GetRequest::accept(birth(ward)).unwrap();
        parties::ListRelationsRequest::accept(relations(ward)).unwrap();
    }

    // Verifies: CNS-073, PTY-065.
    #[test]
    fn a_person_is_of_age_from_the_birthday_on_and_an_unclear_date_counts_to_its_end() {
        let reached = |born, today| of_age(day(born), 18, day(today)).unwrap();
        assert!(!reached("2008-06-02", "2026-06-01"));
        assert!(reached("2008-06-02", "2026-06-02"));
        assert!(!reached("2008-02-29", "2026-02-27"));
        assert!(reached("2008-02-29", "2026-02-28"));
        let last = |date: &str, precision: &str| {
            let precision = format!("PARTY_BIRTH_DATE_PRECISION_{precision}");
            born(&json!({"data": {"dateOfBirth": date, "birthDatePrecision": precision}}))
        };
        assert_eq!(last("2008-02-01", "DAY"), Some(day("2008-02-01")));
        assert_eq!(last("2008-02-01", "MONTH"), Some(day("2008-02-29")));
        assert_eq!(last("2007-02-01", "MONTH"), Some(day("2007-02-28")));
        assert_eq!(last("2008-02-01", "YEAR"), Some(day("2008-12-31")));
        assert_eq!(last("2008-02-01", "OTHER"), None);
        assert_eq!(born(&json!({"data": {"dateOfBirth": "2008-02-01"}})), None);
        assert_eq!(born(&json!({"data": {}})), None);
    }

    // Verifies: CNS-074.
    #[test]
    fn every_ward_is_looked_at_once_a_day() {
        let page = |from: u8, many: u8| -> Vec<String> {
            let all = (from..from.saturating_add(many)).map(|n| format!("{n:03}"));
            all.collect()
        };
        let mut round = Round::default();
        let today = day("2026-06-01");
        assert_eq!(round.next(today), Some(String::new()));
        // An answer that is missing leaves the page to be asked again.
        assert_eq!(round.next(today), Some(String::new()));
        round.went(&page(0, WARDS));
        assert_eq!(round.next(today), Some("019".to_owned()));
        round.went(&page(20, 3));
        assert_eq!(round.next(today), None);
        assert_eq!(round.next(day("2026-06-02")), Some(String::new()));
    }

    // Verifies: CNS-073.
    #[test]
    fn only_an_active_guardian_of_this_person_counts() {
        let ward = WARD.parse().unwrap();
        let now = Instant::parse("2026-06-01T00:00:00.000Z").unwrap();
        let relation = |change: &[(&str, &str)]| {
            let mut one = json!({"kind": "PARTY_RELATION_KIND_GUARDIAN_OF", "toRef": WARD,
                "fromRef": GUARDIAN, "state": "PARTY_RELATION_STATE_ACTIVE",
                "validFrom": "2026-01-01T00:00:00.000Z"});
            for (name, value) in change {
                let fields = one.as_object_mut().unwrap();
                fields.insert((*name).to_owned(), (*value).into());
            }
            guardians(&json!({ "relations": [one] }), ward, now).unwrap()
        };
        assert_eq!(relation(&[]), [GUARDIAN.parse().unwrap()]);
        for change in [
            ("kind", "PARTY_RELATION_KIND_ASSISTANT_OF"),
            ("toRef", GUARDIAN),
            ("state", "PARTY_RELATION_STATE_SUSPENDED"),
            ("validFrom", "2026-06-02T00:00:00.000Z"),
            ("validTo", "2026-06-01T00:00:00.000Z"),
        ] {
            assert!(relation(&[change]).is_empty(), "{change:?}");
        }
        let more = json!({"relations": [], "nextPageToken": "a"});
        assert!(guardians(&more, ward, now).is_none());
        assert!(guardians(&json!({}), ward, now).is_none());
    }

    // Verifies: CNS-047, CNS-073.
    #[test]
    fn a_person_is_asked_about_only_where_the_age_decides() {
        let cell = "cel_01m8qedc00e008000000000001".parse().unwrap();
        let module = Principal::module(cell, Module::Onboarding, "onboarding.SubmitStep").unwrap();
        let give = |purpose: &str| json!({"partyId": WARD, "purpose": purpose});
        let marketing = give("CONSENT_PURPOSE_MARKETING");
        let terms = give("CONSENT_PURPOSE_TERMS");
        assert!(about(&module, "Give", &marketing).is_some());
        assert!(about(&module, "Give", &terms).is_none());
        assert!(about(&module, "Check", &marketing).is_none());
        assert!(about(&module, "PlaceHold", &json!({"subjectRef": WARD})).is_some());
        assert!(about(&module, "PlaceHold", &json!({"subjectRef": "cas_1"})).is_none());
        assert!(about(&module, "Give", &json!({"purpose": 7})).is_none());
    }
}
