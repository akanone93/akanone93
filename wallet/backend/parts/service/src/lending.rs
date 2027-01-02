// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `lending` and what it asks of `parties`, `consent`, `wallets` and `movement`.
//! Its products are documents of `configuration`; without one it offers no loan.

use std::sync::Arc;

use jiff::Timestamp;
use jiff::civil::Date;
use kit_contract::Beside;
use kit_contract::Module;
use kit_contract::UuidText;
use kit_contract::shared::{closure, wallet_use};
use kit_db::Database;
use kit_ids::{
    ApplicationId, CalendarDate, Clock as _, DeviceId, Instant, LoanId, MovementId, PartyId,
};
use kit_ids::{Random, StaffId, SystemClock};
use kit_jobs::Step;
use kit_money::{Currency, Money};
use kit_program::alerts::Alerts;
use kit_program::config::ConfigFault;
use kit_program::ground::PerCall;
use kit_program::jobs::done;
use kit_program::part::{Common, ModuleKeys, Offer};
use kit_program::run::StartFault;
use lending::decision::Assessment;
use lending::ports::{
    Accepted, Assess, Bureau, Calendar, Catalogue, Consent, Copy, Creation, Documents, Facts,
    History, Instalment, Known, Later, Lender, Made, Moved, Movements, Notices, Parties, Payment,
    Received, Reminders, Right, Risk, RiskAnswer, RiskAsk, Signals, Staff, Stores, Written,
};
use lending::product::Terms;
use lending::{CodeKey, LendingModule, Parts};

use serde_json::{Value, json};

use crate::around::Around;
use crate::billers::{money, rows};
use crate::loan_terms;
use crate::net::{Class, Filled, Kind, Net, Outward, step, text};
use standing::absent_boxed;
use standing::{Chosen, House};

/// Everything around `lending`.
struct Peers {
    net: Arc<Net>,
    house: House,
    alerts: Alerts,
    /// None where nothing may be lent.
    terms: Option<Arc<Terms>>,
}

/// The purpose for which this module reads a person.
const CREDIT: &str = "credit_application";

/// The full years of a person on a day. Where only the month or the year of the birth is known,
/// the last day of it counts: nobody is made older than is certain.
fn full_years(born: &str, precision: Option<&str>, today: CalendarDate) -> Option<u16> {
    let born: Date = born.parse().ok()?;
    let today: Date = today.to_string().parse().ok()?;
    let born = match precision?.strip_prefix("PARTY_BIRTH_DATE_PRECISION_")? {
        "DAY" => born,
        "MONTH" => born.last_of_month(),
        "YEAR" => born.last_of_year(),
        _ => return None,
    };
    let years = today.year().checked_sub(born.year())?;
    let before = (today.month(), today.day()) < (born.month(), born.day());
    u16::try_from(years.checked_sub(i16::from(before))?).ok()
}

impl Catalogue for Peers {
    fn terms(&self) -> Later<'_, Option<Arc<Terms>>> {
        let terms = self.terms.clone();
        Box::pin(async move { terms })
    }
}

impl Parties for Peers {
    // What belongs to a loan and which papers are missing says no operation.
    absent_boxed! { None =>
        owns_target(PartyId, &'a str) -> Later<'a, Option<bool>>;
        missing_documents(PartyId, &'a str, &'a [String]) -> Later<'a, Option<Vec<String>>>;
    }

    fn facts(&self, party: PartyId) -> Later<'_, Option<Facts>> {
        Box::pin(async move {
            let party = party.to_string();
            let known = self.net.masked(&party).await.ok()??;
            let wanted = ["date_of_birth", "segment"];
            let data = self.net.fields(&party, CREDIT, &wanted).await.ok()?;
            let (today, _) = self.house.now(SystemClock.now());
            let precision = text(&data, "birthDatePrecision");
            let born = text(&data, "dateOfBirth");
            Some(Facts {
                active: known.state == "ACTIVE",
                age: born.and_then(|born| full_years(&born, precision.as_deref(), today)),
                level: known.level,
                segments: text(&data, "segment").into_iter().collect(),
            })
        })
    }

    fn check_right(&self, person: PartyId, whom: PartyId, right: &'static str) -> Later<'_, Right> {
        Box::pin(async move {
            let (person, whom) = (person.to_string(), whom.to_string());
            match self.net.right(&person, &whom, right).await {
                Ok(true) => Right::Held,
                Ok(false) => Right::none(),
                Err(_) => Right::Unanswered,
            }
        })
    }

    fn deceased(&self, party: PartyId) -> Later<'_, Option<bool>> {
        Box::pin(async move {
            let found = self.net.masked(&party.to_string()).await.ok()??;
            Some(found.state == "DECEASED")
        })
    }

    fn telephone(&self, party: PartyId) -> Later<'_, Option<String>> {
        Box::pin(async move {
            let party = party.to_string();
            self.net.contact(&party, CREDIT, "phone").await.ok()?
        })
    }

    fn name(&self, party: PartyId) -> Later<'_, Option<String>> {
        Box::pin(async move { self.net.masked(&party.to_string()).await.ok()??.name })
    }
}

impl Stores for Peers {
    absent_boxed! { None => store(DeviceId) -> Later<'a, Option<String>>; }
}

impl Consent for Peers {
    fn given(&self, party: PartyId, purpose: &'static str) -> Later<'_, Option<bool>> {
        Box::pin(async move {
            let party = party.to_string();
            self.net.consented(&party, purpose, None, &[]).await.ok()
        })
    }
}

impl Risk for Peers {
    // `risk` has no kind of decision for an application of a loan.
    absent_boxed! { None => decide(RiskAsk) -> Later<'a, Option<RiskAnswer>>; }
}

impl Bureau for Peers {
    absent_boxed! { None =>
        request_report(ApplicationId, PartyId) -> Later<'a, Option<()>>;
    }

    fn remove_record<'a>(
        &'a self,
        loan: LoanId,
        borrower: PartyId,
        content: &'a str,
    ) -> Later<'a, Option<()>> {
        Box::pin(async move {
            let stored: Value = serde_json::from_str(content).ok()?;
            let period = text(&stored, "period")?;
            let key = step(&["bureau_removal", &loan.to_string()]).ok()?;
            let sent = self.records(&key, "removal", &period, loan, borrower, &stored);
            // A removal that the bureau rejects is not done.
            sent.await?.then_some(())
        })
    }

    fn submit_record<'a>(
        &'a self,
        loan: LoanId,
        borrower: PartyId,
        period: &'a str,
        number: u32,
        content: &'a str,
    ) -> Later<'a, Option<bool>> {
        Box::pin(async move {
            let stored: Value = serde_json::from_str(content).ok()?;
            let (id, count) = (loan.to_string(), number.to_string());
            let key = step(&["bureau_record", &id, period, &count]).ok()?;
            let kind = if number > 1 { "correction" } else { "regular" };
            self.records(&key, kind, period, loan, borrower, &stored)
                .await
        })
    }
}

impl Signals for Peers {
    fn raise(&self, code: &'static str, _: &str) {
        self.alerts.raise(code);
    }
}

impl History for Peers {
    absent_boxed! { None => read(PartyId) -> Later<'a, Option<()>>; }
}

impl Notices for Peers {
    fn documents_missing<'a>(
        &'a self,
        application: ApplicationId,
        borrower: PartyId,
        number: i32,
        documents: &'a [String],
    ) -> Later<'a, bool> {
        Box::pin(async move {
            let (application, number) = (application.to_string(), number.to_string());
            let Ok(key) = step(&["documents_missing", &application, &number]) else {
                return false;
            };
            let values = Filled::default().text("documents", &documents.join(", "));
            let told = self
                .net
                .tell("loan_documents_missing", borrower, &key, values);
            told.await.is_ok()
        })
    }
}

impl Reminders for Peers {
    fn remind<'a>(
        &'a self,
        key: &'a str,
        borrower: PartyId,
        template: &'static str,
    ) -> Later<'a, bool> {
        Box::pin(async move {
            let Ok(key) = step(&["remind", template, key]) else {
                return false;
            };
            let template = format!("loan_{template}");
            let told = self.net.tell(&template, borrower, &key, Filled::default());
            told.await.is_ok()
        })
    }
}

impl Assess for Peers {
    absent_boxed! { None =>
        assess(ApplicationId, i32, PartyId) -> Later<'a, Option<Assessment>>;
    }
}

impl Staff for Peers {
    absent_boxed! { None =>
        related(StaffId, PartyId) -> Later<'a, Option<bool>>;
        limit(StaffId) -> Later<'a, Option<i64>>;
    }
}

impl Documents for Peers {
    absent_boxed! { false =>
        text(PartyId, &'a str) -> Later<'a, bool>;
        deliver(PartyId, &'a str) -> Later<'a, bool>;
    }
    absent_boxed! { None =>
        guarantee(PartyId, &'a str) -> Later<'a, Option<String>>;
        make(ApplicationId, &'a str, &'a str) -> Later<'a, Option<Written>>;
    }
}

impl Calendar for Peers {
    fn date_of(&self, at: Instant) -> Option<Date> {
        self.house.now(at).0.to_string().parse().ok()
    }

    fn minute_of_day(&self, at: Instant) -> Option<u16> {
        Some(self.house.now(at).1)
    }

    fn business(&self, date: Date) -> bool {
        let day = CalendarDate::parse(&date.to_string());
        day.is_ok_and(|day| self.house.business(day))
    }
}

impl Movements for Peers {
    // The engine books none of the types of loans on the word of this module yet.
    absent_boxed! { None =>
        submit(Payment) -> Later<'a, Option<Moved>>;
        enquire(&'a str) -> Later<'a, Option<Known>>;
        provision(&'a str, Money) -> Later<'a, Option<Moved>>;
        batch(&'a str) -> Later<'a, Option<Option<(PartyId, Money)>>>;
        reserved(MovementId) -> Later<'a, Option<Option<Received>>>;
        report(MovementId, bool) -> Later<'a, Option<()>>;
        arrived(&'a str, Money) -> Later<'a, Option<bool>>;
        repayment(MovementId) -> Later<'a, Option<Option<Received>>>;
        put_mandate(&'a str, LoanId, &'a str, bool) -> Later<'a, Option<String>>;
    }

    fn available<'a>(&'a self, wallet: &'a str) -> Later<'a, Option<i64>> {
        Box::pin(async move {
            let (_, available) = self.net.balance(wallet).await.ok()?;
            Some(available.minor_units())
        })
    }

    fn end_mandate<'a>(&'a self, mandate: &'a str) -> Later<'a, Option<()>> {
        Box::pin(async move {
            let key = step(&["end_mandate", mandate]).ok()?;
            self.net.end_mandate(&key, mandate).await.ok()
        })
    }
}

/// One line of `SubmitRecords` from the stored record, with its outstanding amount; nothing
/// where a value is missing.
fn record_line(loan: &str, person: &Value, stored: &Value) -> Option<(Value, Value)> {
    let currency = text(stored, "currency")?;
    let sum = |name: &str| {
        let units = stored.get(name)?.as_i64()?;
        Some(json!({"minor_units": units.to_string(), "currency_code": currency}))
    };
    let line = json!({"loan_ref": loan, "person": person,
        "opened_on": text(stored, "openedOn")?, "amount": sum("principal")?,
        "outstanding": sum("outstanding")?, "overdue": sum("overdue")?,
        "days_late": stored.get("daysLate")?.as_u64()?, "state": text(stored, "state")?});
    Some((line, sum("outstanding")?))
}

/// Whether the bureau took the one line; nothing where its answer does not say it of this loan.
fn taken(answer: &Value, loan: &str) -> Option<bool> {
    let accepted = answer.get("accepted_count")?.as_u64()?;
    let rejected = answer.get("rejected")?.as_array()?;
    match (accepted, rejected.as_slice()) {
        (1, []) => Some(true),
        (0, [line]) if text(line, "loan_ref")? == loan => Some(false),
        _ => None,
    }
}

impl Peers {
    /// The borrower as the bureau gets them: a verified name and the whole date of birth. They
    /// go into the request alone.
    async fn reported_person(&self, party: PartyId) -> Option<Value> {
        let party = party.to_string();
        let [latin, local] = self.net.names(&party, CREDIT).await.ok()?;
        let wanted = ["date_of_birth"];
        let data = self.net.fields(&party, CREDIT, &wanted).await.ok()?;
        if text(&data, "birthDatePrecision")? != "PARTY_BIRTH_DATE_PRECISION_DAY" {
            return None;
        }
        Some(
            json!({"kind": "person", "name": {"display": latin.or(local)?},
            "birth_date": text(&data, "dateOfBirth")?}),
        )
    }

    /// `SubmitRecords` of one line.
    async fn records(
        &self,
        key: &UuidText,
        kind: &str,
        period: &str,
        loan: LoanId,
        borrower: PartyId,
        stored: &Value,
    ) -> Option<bool> {
        let loan = loan.to_string();
        let person = self.reported_person(borrower).await?;
        let (line, total) = record_line(&loan, &person, stored)?;
        let content = json!({"period": period, "kind": kind, "line_count": 1,
            "total_outstanding": total, "lines": [line]});
        let what = Outward {
            kind: Kind::CreditBureau,
            operation: "SubmitRecords",
            purpose: "credit_records",
            owner: Some(&loan),
            consent: None,
        };
        let said = self.net.outward(what, key, &content).await.ok()?;
        match said.class {
            Class::Done => taken(&said.content, &loan),
            // A refusal of the whole submission says nothing of the line.
            Class::Refused | Class::Accepted => None,
        }
    }
}

/// An amount of the lender in the smallest unit, only in the currency of the loan and never
/// below zero.
fn owed(value: &Value, name: &str, currency: Currency) -> Option<i64> {
    let found = money(value, name).ok()??;
    let fits = found.currency() == currency && found.minor_units() >= 0;
    fits.then_some(found.minor_units())
}

fn instalment(row: &Value, currency: Currency) -> Option<Instalment> {
    Some(Instalment {
        due_on: text(row, "due_on")?.parse().ok()?,
        principal: owed(row, "principal", currency)?,
        interest: owed(row, "interest", currency)?,
        fees: owed(row, "fees", currency)?,
        penalty: owed(row, "penalty", currency)?,
        paid: owed(row, "paid", currency)?,
    })
}

/// A loan as its lender states it. Nothing where the answer is about another loan, is not
/// complete or mixes currencies.
fn copied(reference: &str, loan: &Value, list: &Value) -> Option<Copy> {
    if text(loan, "loan_ref")? != reference {
        return None;
    }
    let currency = money(loan, "principal_left").ok()??.currency();
    let settlement = match loan.get("settlement_amount") {
        None | Some(Value::Null) => None,
        Some(_) => Some(owed(loan, "settlement_amount", currency)?),
    };
    let as_of: Timestamp = text(loan, "as_of")?.parse().ok()?;
    let lines = rows(list, "instalments")?;
    Some(Copy {
        currency: currency.code().to_owned(),
        state: text(loan, "state")?,
        principal_left: owed(loan, "principal_left", currency)?,
        interest_due: owed(loan, "interest_due", currency)?,
        penalty_due: owed(loan, "penalty_due", currency)?,
        days_late: loan.get("days_late")?.as_u64()?.try_into().ok()?,
        settlement,
        instalments: lines
            .iter()
            .map(|row| instalment(row, currency))
            .collect::<Option<_>>()?,
        as_of: as_of.as_millisecond(),
    })
}

impl Lender for Peers {
    fn copy<'a>(&'a self, reference: &'a str, settle_on: Date) -> Later<'a, Option<Copy>> {
        Box::pin(async move {
            let asked = json!({"loan_ref": reference, "settle_on": settle_on.to_string()});
            let loan = self
                .net
                .enquire(Kind::LoanProvider, "GetLoan", "enquiry", &asked);
            let loan = loan.await.ok()??;
            let asked = json!({"loan_ref": reference});
            let list = self
                .net
                .enquire(Kind::LoanProvider, "ListInstalments", "enquiry", &asked);
            copied(reference, &loan, &list.await.ok()??)
        })
    }

    // A creation needs an offer and an approval, and a repayment a kind and a time that the
    // module does not give.
    absent_boxed! { None =>
        create(Creation) -> Later<'a, Option<Made>>;
        made(LoanId) -> Later<'a, Option<Made>>;
        repay(&'a str, &'a str, Money) -> Later<'a, Option<Accepted>>;
        repaid(&'a str) -> Later<'a, Option<Accepted>>;
    }
}

/// The module of a release, with the calendar and the hours of the debits.
pub(crate) type Held = (Arc<LendingModule>, House, Vec<u32>);

/// Which of these times of the day has passed last; nothing before the first.
fn slot(hours: &[u32], minute: u16) -> Option<u8> {
    let passed = hours
        .iter()
        .filter(|hour| **hour <= u32::from(minute))
        .count();
    u8::try_from(passed.checked_sub(1)?).ok()
}

pub(crate) async fn serve(
    mut common: Common,
    database: Database,
    around: Around,
    keys: &ModuleKeys,
    random: Arc<dyn Random>,
) -> Result<(), StartFault> {
    common.delivers::<lending::LendingEvent>(&database, &around.alerts)?;
    let jobs = common.jobs(Module::Lending, &database, &around.alerts, &random);
    common
        .check(
            lending::Storage,
            &database,
            random.as_ref(),
            lending::QUERIES,
        )
        .await?;
    let register = include_str!("../../../../registers/settings/lending.json");
    let keys = keys.clone();
    let random_of = random.clone();
    let module = around.live_released(register, move |around, chosen, release| {
        let house = House::of(&around.own, release)?;
        let parties = include_str!("../../../../registers/settings/parties.json");
        let parties = Chosen::released(parties, release)?;
        let loans = rulings::loans(release.all())?;
        let terms = loan_terms::terms(chosen, &parties, house.currency, loans, &around.alerts)?;
        let hours = chosen.minutes("lending.debitHours")?;
        let days = house.clone();
        let peers = Arc::new(Peers {
            net: around.net.clone(),
            house,
            alerts: around.alerts.clone(),
            terms: terms.map(Arc::new),
        });
        let codes = CodeKey::new(&keys.mark).ok_or(ConfigFault::Invalid("keys", "a module key"))?;
        let module = LendingModule::new(Parts {
            codes: Arc::new(codes),
            catalogue: peers.clone(),
            parties: peers.clone(),
            stores: peers.clone(),
            consent: peers.clone(),
            risk: peers.clone(),
            bureau: peers.clone(),
            history: peers.clone(),
            notices: peers.clone(),
            reminders: peers.clone(),
            assess: peers.clone(),
            lender: peers.clone(),
            signals: peers.clone(),
            staff: peers.clone(),
            documents: peers.clone(),
            movements: peers.clone(),
            calendar: peers,
            random: random_of.clone(),
            clock: Arc::new(SystemClock),
        });
        Ok((Arc::new(module), days, hours))
    })?;
    let module = Arc::new(module);
    let inbox = crate::news::to_lending(module.clone());
    common.receives(Module::Lending, &database, inbox);
    let work = kit_program::jobs!(jobs, module;
        day_end => |ctx| {
            let held = module.now();
            let (today, _) = held.1.now(SystemClock.now());
            done(held.0.close_day(&mut ctx, today.plus_days(-1)?).await)
        };
        run_debits => |ctx| {
            let held = module.now();
            match slot(&held.2, held.1.now(SystemClock.now()).1) {
                Some(slot) => done(held.0.run_debits(&mut ctx, slot).await),
                None => Some(Step::Idle),
            }
        };
        tidy => |ctx| done(module.now().0.tidy(&mut ctx).await);
    );
    let offer = Offer {
        database,
        module: lending::Storage,
        service: "wallet.v1.LendingService",
        operations: lending::OPERATIONS,
        door: move |host: PerCall<lending::Storage>| {
            let held = module.now();
            let shared = Beside(
                closure::DbDoor(held.0.clone(), host.clone()),
                wallet_use::DbDoor(held.0.clone(), host.clone()),
            );
            Beside(lending::DbDoor(held.0.clone(), host), shared)
        },
    };
    let shared = &[closure::OPERATIONS, wallet_use::OPERATIONS];
    Box::pin(common.serve_sharing(offer, shared, random, work)).await
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use kit_ids::CalendarDate;
    use serde_json::json;

    use super::{copied, full_years, record_line, taken};

    // Verifies: ARC-105.
    #[test]
    fn a_loan_of_a_lender_counts_only_whole() {
        let sum = |units: &str| json!({"minor_units": units, "currency_code": "KWD"});
        let loan = json!({"loan_ref": "L1", "state": "active", "principal_left": sum("700"),
            "interest_due": sum("5"), "penalty_due": sum("0"), "days_late": 0,
            "as_of": "2027-01-02T10:00:00Z"});
        let row = json!({"due_on": "2027-02-01", "principal": sum("700"),
            "interest": sum("5"), "fees": sum("0"), "penalty": sum("0"), "paid": sum("0")});
        let list = json!({"instalments": [row]});
        let copy = copied("L1", &loan, &list);
        assert_eq!(
            copy.as_ref().map(|c| (c.principal_left, c.settlement)),
            Some((700, None))
        );
        assert_eq!(copied("L1", &loan, &list), copy);
        assert_eq!(copied("L2", &loan, &list), None);
        assert_eq!(copied("L1", &loan, &json!({})), None);
        let mut other = loan.clone();
        let field = other.get_mut("interest_due").unwrap();
        *field = json!({"minor_units": "5", "currency_code": "USD"});
        assert_eq!(copied("L1", &other, &list), None);
        let field = other.get_mut("interest_due").unwrap();
        *field = sum("-5");
        assert_eq!(copied("L1", &other, &list), None);
    }

    // Verifies: LND-017.
    #[test]
    fn nobody_is_older_than_is_certain() {
        let age = |born: &str, known: &str, today: &str| {
            let word = format!("PARTY_BIRTH_DATE_PRECISION_{known}");
            full_years(born, Some(&word), CalendarDate::parse(today).ok()?)
        };
        assert_eq!(age("2008-06-15", "DAY", "2026-06-14"), Some(17));
        assert_eq!(age("2008-06-15", "DAY", "2026-06-15"), Some(18));
        assert_eq!(age("2008-06-01", "MONTH", "2026-06-29"), Some(17));
        assert_eq!(age("2008-01-01", "YEAR", "2026-12-30"), Some(17));
        assert_eq!(age("2008-01-01", "YEAR", "2026-12-31"), Some(18));
        assert_eq!(age("2008-02-29", "DAY", "2026-02-28"), Some(17));
        // Not born yet, no date, and a precision that nobody gave.
        assert_eq!(age("2027-01-01", "DAY", "2026-12-31"), None);
        assert_eq!(age("", "DAY", "2026-12-31"), None);
        assert_eq!(age("2000-01-01", "UNSPECIFIED", "2026-12-31"), None);
        let today = CalendarDate::parse("2026-12-31").ok();
        assert_eq!(
            today.and_then(|day| full_years("2000-01-01", None, day)),
            None
        );
    }

    // Verifies: LND-130, LND-094.
    #[test]
    fn a_record_goes_whole_and_only_a_clear_answer_counts() {
        let stored = json!({"currency": "KWD", "principal": 900, "outstanding": 700,
            "overdue": 50, "daysLate": 3, "state": "overdue", "openedOn": "2026-05-01"});
        let person = json!({"kind": "person"});
        let (line, total) = record_line("L1", &person, &stored).unzip();
        assert_eq!(
            total,
            Some(json!({"minor_units": "700", "currency_code": "KWD"}))
        );
        assert_eq!(
            line.and_then(|l| l.get("days_late").cloned()),
            Some(json!(3))
        );
        let old = json!({"currency": "KWD", "principal": 900, "outstanding": 700});
        assert!(record_line("L1", &person, &old).is_none());
        let answer = |n: u32, rejected: &serde_json::Value| json!({"accepted_count": n, "rejected": rejected});
        assert_eq!(taken(&answer(1, &json!([])), "L1"), Some(true));
        let refused = answer(0, &json!([{"loan_ref": "L1"}]));
        assert_eq!(taken(&refused, "L1"), Some(false));
        let other = answer(0, &json!([{"loan_ref": "L2"}]));
        assert_eq!(taken(&other, "L1"), None);
        assert_eq!(taken(&answer(0, &json!([])), "L1"), None);
        assert_eq!(taken(&json!({}), "L1"), None);
    }
}
