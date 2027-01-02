// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, and the outside of the module: a clock that the test
//! sets and ports that the test controls.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use kit_contract::{
    Admitted, Call, Code, Declared, PersonalText, Principal, Refusal, Signed, UuidText,
};
use kit_db::{Context, DbError};
use kit_errors::GeneralError;
use kit_ids::{BusinessDate, CellId, Instant, PartyId, ReportId, StaffId};
use kit_ids::{FixedClock, SeededRandom};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use reporting::{
    Alert, Alerts, Answer, Books, Cases, Configuration, DayExport, Delivery, Fact, FileKey, Files,
    Outside, PseudonymKey, ReportError, ReportModule, Residence, Sent, Settings, Staff, Statements,
    Suspicion, Total, Unavailable, YearlyStatement,
};

/// 2026-12-01T09:15:04.120Z
pub(crate) const NOW: i64 = 1_796_116_504_120;
pub(crate) const DAY_MILLIS: i64 = 86_400_000;
pub(crate) const MAKER: &str = "stf_01jv000000e00800000000000b";
pub(crate) const CHECKER: &str = "stf_01jv000000e00800000000000h";
pub(crate) const SECOND: &str = "stf_01jv000000e00800000000000k";
pub(crate) const PARTY: &str = "pty_01jv000000e00800000000000a";
pub(crate) const PARTY_TWO: &str = "pty_01jv000000e00800000000000g";
pub(crate) const BASE: [&str; 6] = [
    "wallet.report.view",
    "wallet.report.confidential",
    "wallet.report.finance",
    "wallet.report.regulatory.prepare",
    "wallet.report.regulatory.approve",
    "wallet.report.regulatory.send",
];

/// Why a call of a test did not answer.
#[derive(Debug)]
#[allow(dead_code, reason = "the fields are read through Debug")]
pub(crate) enum Stop {
    Database(DbError),
    Refused(Refusal<ReportError>),
}

impl From<DbError> for Stop {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

/// An operation that acts answers with a halt.
impl From<kit_contract::Halt<ReportError>> for Stop {
    fn from(halt: kit_contract::Halt<ReportError>) -> Self {
        match halt {
            kit_contract::Halt::Module(error) => Self::Refused(error.into()),
            kit_contract::Halt::Passed(passed) => Self::Refused(Refusal::Passed(passed)),
            other @ kit_contract::Halt::Unknown(_) => panic!("halted: {other:?}"),
        }
    }
}

impl From<Refusal<ReportError>> for Stop {
    fn from(refusal: Refusal<ReportError>) -> Self {
        Self::Refused(refusal)
    }
}

pub(crate) fn refused<T: core::fmt::Debug>(result: Result<T, Stop>, error: ReportError) {
    let wanted = Stop::Refused(error.into());
    assert_eq!(format!("{:?}", result.unwrap_err()), format!("{wanted:?}"));
}

pub(crate) fn general<T: core::fmt::Debug>(result: Result<T, Stop>, error: GeneralError) {
    let wanted = Stop::Refused(error.into());
    assert_eq!(format!("{:?}", result.unwrap_err()), format!("{wanted:?}"));
}

/// Calls a changing operation in a transaction that a refusal rolls back.
macro_rules! change {
    ($world:expr, $method:ident, $admitted:expr, $request:expr) => {{
        let admitted = $admitted;
        let request = $request;
        let module = &$world.module;
        let mut context = $world.context();
        context
            .transaction_boxed::<_, $crate::world::Stop, _>(
                kit_db::Cause::operation("report.Test"),
                |tx| {
                    let (admitted, request) = (&admitted, request.clone());
                    Box::pin(async move {
                        let answer = reporting::ReportApi::$method(module, tx, admitted, request);
                        Ok(answer.await?)
                    })
                },
            )
            .await
    }};
}

macro_rules! read {
    ($world:expr, $method:ident, $admitted:expr, $request:expr) => {{
        let mut context = $world.context();
        reporting::ReportApi::$method(&$world.module, &mut context, &$admitted, $request)
            .await
            .map_err($crate::world::Stop::from)
    }};
}

pub(crate) use {change, read};

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap()
}

fn answer<'a, T: Send + 'a>(value: Result<T, Unavailable>) -> Answer<'a, T> {
    Box::pin(core::future::ready(value))
}

/// Everything outside the module.
#[derive(Default)]
pub(crate) struct Fakes {
    pub(crate) settings: Mutex<Settings>,
    pub(crate) open_days: Mutex<Vec<String>>,
    /// Closed days, oldest first.
    pub(crate) closed_days: Mutex<Vec<String>>,
    /// Alerts that the port refuses before it takes one.
    pub(crate) alerts_failing: Mutex<u32>,
    /// Records of the owners, by data set and day.
    pub(crate) rows: Mutex<BTreeMap<(String, String), Vec<Fact>>>,
    /// What the owner states beside its records.
    pub(crate) extra: Mutex<Vec<Total>>,
    pub(crate) residence: Mutex<Vec<Residence>>,
    pub(crate) areas: Mutex<Vec<String>>,
    /// Cases with an approved report of suspicion.
    pub(crate) suspicions: Mutex<Vec<String>>,
    pub(crate) concerned: Mutex<Vec<String>>,
    pub(crate) taken: Mutex<Vec<(String, ReportId)>>,
    pub(crate) rights: Mutex<Vec<(String, String)>>,
    pub(crate) export_refused: Mutex<bool>,
    pub(crate) exports: Mutex<Vec<u64>>,
    pub(crate) files: Mutex<BTreeMap<(String, String), Vec<u8>>>,
    pub(crate) named: Mutex<u64>,
    pub(crate) store_away: Mutex<bool>,
    /// Parts that may still be stored before the store stops.
    pub(crate) puts_left: Mutex<Option<u32>>,
    pub(crate) answers: Mutex<Vec<Sent>>,
    pub(crate) sent: Mutex<Vec<(String, Vec<u8>)>>,
    pub(crate) alerts: Mutex<Vec<Alert>>,
    pub(crate) statements: Mutex<Vec<YearlyStatement>>,
    /// Statements that the port takes before it stops.
    pub(crate) statements_left: Mutex<Option<u32>>,
    pub(crate) exports_of_days: Mutex<BTreeMap<String, DayExport>>,
}

/// The general ledger or the warehouse of a test.
#[derive(Default)]
pub(crate) struct Sink {
    pub(crate) down: Mutex<bool>,
    /// Every try, by its reference.
    pub(crate) got: Mutex<Vec<(String, Vec<u8>)>>,
}

impl Delivery for Sink {
    fn send<'a>(
        &'a self,
        reference: &'a str,
        _: &'a str,
        file: &'a [u8],
    ) -> core::pin::Pin<Box<dyn Future<Output = Sent> + Send + 'a>> {
        locked(&self.got).push((reference.to_owned(), file.to_vec()));
        let sent = if *locked(&self.down) {
            Sent::Unknown
        } else {
            Sent::Receipt("RC9".to_owned())
        };
        Box::pin(core::future::ready(sent))
    }
}

impl Configuration for Fakes {
    fn current(&self) -> Arc<Settings> {
        Arc::new(locked(&self.settings).clone())
    }
}

impl Books for Fakes {
    fn closed(&self, from: BusinessDate, to: BusinessDate) -> Answer<'_, bool> {
        let (from, to) = (from.to_string(), to.to_string());
        let open = locked(&self.open_days);
        answer(Ok(!open.iter().any(|day| *day >= from && *day <= to)))
    }

    fn totals<'a>(
        &'a self,
        data_set: &'a str,
        from: BusinessDate,
        to: BusinessDate,
    ) -> Answer<'a, Vec<Total>> {
        let (from, to) = (from.to_string(), to.to_string());
        let mut sums = BTreeMap::<(String, Option<String>), (Option<i64>, i64)>::new();
        for ((set, day), facts) in locked(&self.rows).iter() {
            if set != data_set || *day < from || *day > to {
                continue;
            }
            for fact in facts {
                let currency = fact.amount.map(|a| a.currency().code().to_owned());
                let sum = sums.entry((fact.category.clone(), currency)).or_default();
                if let Some(amount) = fact.amount {
                    sum.0 = Some(sum.0.unwrap_or(0) + amount.minor_units());
                }
                sum.1 += 1;
            }
        }
        let own = sums
            .into_iter()
            .map(|((category, currency), (minor_units, records))| Total {
                category,
                currency,
                minor_units,
                records,
            });
        let extra = locked(&self.extra).clone();
        answer(Ok(own.chain(extra).collect()))
    }

    fn rows<'a>(&'a self, data_set: &'a str, day: BusinessDate) -> Answer<'a, Vec<Fact>> {
        let key = (data_set.to_owned(), day.to_string());
        let rows = locked(&self.rows).get(&key).cloned().unwrap_or_default();
        answer(Ok(rows))
    }

    fn closed_after(&self, after: Option<BusinessDate>) -> Answer<'_, Vec<BusinessDate>> {
        let days = locked(&self.closed_days);
        let after = after.map_or_else(String::new, |day| day.to_string());
        let days = days.iter().filter(|day| **day > after);
        answer(Ok(days
            .map(|day| BusinessDate::parse(day).unwrap())
            .collect()))
    }

    fn day_export(&self, day: BusinessDate) -> Answer<'_, DayExport> {
        let found = locked(&self.exports_of_days).get(&day.to_string()).cloned();
        // A day without postings.
        answer(Ok(found.unwrap_or_else(|| DayExport {
            totals: Vec::new(),
            control_sum: String::new(),
        })))
    }

    fn residence(&self, _: BusinessDate) -> Answer<'_, Vec<Residence>> {
        answer(Ok(locked(&self.residence).clone()))
    }
}

impl Cases for Fakes {
    fn suspicion<'a>(&'a self, case_id: &'a str) -> Answer<'a, Option<Suspicion>> {
        let known = locked(&self.suspicions).iter().any(|c| c == case_id);
        answer(Ok(known.then(|| Suspicion {
            party_ids: vec![PartyId::parse(PARTY).unwrap()],
            movement_ids: vec!["mov_01jv000000e00800000000000a".to_owned()],
            grounds: vec!["structuring".to_owned()],
            reasoning: PersonalText::new("many amounts below the limit".to_owned()),
            due_at: Instant::from_unix_millis(NOW + 5 * DAY_MILLIS).unwrap(),
        })))
    }

    fn taken<'a>(&'a self, case_id: &'a str, report: ReportId) -> Answer<'a, ()> {
        locked(&self.taken).push((case_id.to_owned(), report));
        answer(Ok(()))
    }
}

impl Staff for Fakes {
    fn concerns<'a>(&'a self, staff: StaffId, _: &'a [PartyId]) -> Answer<'a, bool> {
        answer(Ok(locked(&self.concerned).contains(&staff.to_string())))
    }

    fn areas(&self, _: StaffId) -> Answer<'_, Vec<String>> {
        answer(Ok(locked(&self.areas).clone()))
    }

    fn holds<'a>(&'a self, staff: StaffId, permission: &'a str) -> Answer<'a, bool> {
        let wanted = (staff.to_string(), permission.to_owned());
        answer(Ok(locked(&self.rights).contains(&wanted)))
    }

    fn export_personal(&self, _: StaffId, _: Option<StaffId>, records: u64) -> Answer<'_, bool> {
        locked(&self.exports).push(records);
        answer(Ok(!*locked(&self.export_refused)))
    }
}

impl Files for Fakes {
    fn reference(&self) -> Option<String> {
        let mut named = locked(&self.named);
        *named += 1;
        Some(format!("{:032x}", *named))
    }

    fn put<'a>(&'a self, run: &'a str, reference: &'a str, bytes: Vec<u8>) -> Answer<'a, ()> {
        if let Some(left) = locked(&self.puts_left).as_mut() {
            if *left == 0 {
                return answer(Err(Unavailable));
            }
            *left -= 1;
        }
        locked(&self.files).insert((reference.to_owned(), run.to_owned()), bytes);
        answer(Ok(()))
    }

    fn get<'a>(&'a self, run: &'a str, reference: &'a str) -> Answer<'a, Vec<u8>> {
        let key = (reference.to_owned(), run.to_owned());
        let found = locked(&self.files).get(&key).cloned();
        answer(found.ok_or(Unavailable))
    }

    fn remove<'a>(&'a self, reference: &'a str) -> Answer<'a, ()> {
        if *locked(&self.store_away) {
            return answer(Err(Unavailable));
        }
        locked(&self.files).retain(|(kept, _), _| kept != reference);
        answer(Ok(()))
    }
}

impl Delivery for Fakes {
    fn send<'a>(
        &'a self,
        reference: &'a str,
        _: &'a str,
        file: &'a [u8],
    ) -> core::pin::Pin<Box<dyn Future<Output = Sent> + Send + 'a>> {
        locked(&self.sent).push((reference.to_owned(), file.to_vec()));
        let mut answers = locked(&self.answers);
        let next = if answers.is_empty() {
            Sent::Receipt("RC1".to_owned())
        } else {
            answers.remove(0)
        };
        Box::pin(core::future::ready(next))
    }
}

impl Statements for Fakes {
    fn send<'a>(&'a self, statement: &'a YearlyStatement) -> Answer<'a, ()> {
        if let Some(left) = locked(&self.statements_left).as_mut() {
            if *left == 0 {
                return answer(Err(Unavailable));
            }
            *left -= 1;
        }
        locked(&self.statements).push(statement.clone());
        answer(Ok(()))
    }
}

impl Alerts for Fakes {
    fn raise(&self, alert: Alert) -> Answer<'_, ()> {
        let mut failing = locked(&self.alerts_failing);
        if *failing > 0 {
            *failing -= 1;
            return answer(Err(Unavailable));
        }
        locked(&self.alerts).push(alert);
        answer(Ok(()))
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) fakes: Arc<Fakes>,
    pub(crate) clock: Arc<FixedClock>,
    pub(crate) module: ReportModule,
    pub(crate) ledger: Arc<Sink>,
    pub(crate) warehouse: Arc<Sink>,
    keys: AtomicU32,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(reporting::MIGRATIONS).await;
        let fakes = Arc::new(Fakes::default());
        locked(&fakes.areas).push("finance".to_owned());
        let clock = Arc::new(FixedClock::new(Instant::from_unix_millis(NOW).unwrap()));
        let (ledger, warehouse) = (Arc::new(Sink::default()), Arc::new(Sink::default()));
        let module = ReportModule::new(Outside {
            general_ledger: ledger.clone(),
            warehouse: warehouse.clone(),
            pseudonyms: PseudonymKey::new(&[9; 32]).unwrap(),
            clock: clock.clone(),
            random: Arc::new(SeededRandom::new(7)),
            configuration: fakes.clone(),
            books: fakes.clone(),
            cases: fakes.clone(),
            staff: fakes.clone(),
            files: fakes.clone(),
            delivery: fakes.clone(),
            alerts: fakes.clone(),
            statements: fakes.clone(),
            key: FileKey::new(&[5; 32]).unwrap(),
        });
        Self {
            db,
            fakes,
            clock,
            module,
            ledger,
            warehouse,
            keys: AtomicU32::new(1),
        }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("report", "stf_1")
    }

    pub(crate) fn set_clock(&self, millis: i64) {
        self.clock.set(Instant::from_unix_millis(millis).unwrap());
    }

    pub(crate) fn settings(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut locked(&self.fakes.settings));
    }

    pub(crate) fn key(&self) -> String {
        let n = self.keys.fetch_add(1, Ordering::SeqCst);
        format!("00000000-0000-4000-8000-{n:012}")
    }

    /// A call of staff with these permissions and a new key.
    pub(crate) fn staff<O: Declared>(&self, who: &str, permissions: &[&str]) -> Admitted<O> {
        staff_with_key(who, permissions, &self.key())
    }

    /// Puts records of an owner for a day and fills the read model from them.
    pub(crate) async fn fill(&self, set: &'static str, day: &str, rows: &[(&str, &str, i64)]) {
        let facts = rows
            .iter()
            .map(|(key, category, amount)| fact(set, key, day, category, *amount));
        let at = (set.to_owned(), day.to_owned());
        locked(&self.fakes.rows).insert(at, facts.collect());
        let mut context = self.context();
        let day = BusinessDate::parse(day).unwrap();
        self.module.fill(&mut context, set, day).await.unwrap();
    }

    /// Does every waiting run.
    pub(crate) async fn work(&self) {
        let mut context = self.context();
        while self.module.work(&mut context).await.unwrap().is_some() {}
    }

    /// The lines that the database answers.
    pub(crate) fn lines(&self, question: &str) -> Vec<String> {
        let answer = self.db.ask(question);
        answer.lines().map(str::to_owned).collect()
    }

    pub(crate) fn count(&self, question: &str) -> u64 {
        self.db.ask(question).parse().unwrap()
    }
}

pub(crate) fn fact(set: &'static str, key: &str, day: &str, category: &str, amount: i64) -> Fact {
    Fact {
        data_set: set,
        record_key: key.to_owned(),
        version: 1,
        business_date: day.to_owned(),
        category: category.to_owned(),
        amount: Some(Money::new(Currency::parse("USD").unwrap(), amount)),
        party_id: (set == "movements").then(|| PartyId::parse(PARTY).unwrap()),
        detail: None,
    }
}

pub(crate) fn staff_with_key<O: Declared>(
    who: &str,
    permissions: &[&str],
    key: &str,
) -> Admitted<O> {
    let held = permissions.iter().map(|p| Code::parse(p).unwrap());
    let mut signed = Signed::proven(StaffId::parse(who).unwrap(), held)
        .with_reason(PersonalText::new("a reason".to_owned()));
    if O::OPERATION.name == "ApproveSubmission" {
        signed = signed
            .proven_twice(StaffId::parse(SECOND).unwrap())
            .unwrap();
    }
    let home = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
    let principal = Principal::staff(home, signed);
    let deadline = Instant::from_unix_millis(4_102_444_800_000).unwrap();
    let call = Call::new(principal, deadline).with_key(UuidText::parse(key).unwrap());
    Admitted::check(&call).unwrap()
}
