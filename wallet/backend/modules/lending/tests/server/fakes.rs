// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stand-ins for the parts that the module asks, with switches for what goes wrong.

use core::future::ready;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use jiff::civil::{Date, Weekday, date};
use kit_ids::{ApplicationId, DeviceId, PartyId};
use kit_ids::{Instant, LoanId, MovementId, StaffId};
use kit_money::Money;
use kit_money::{Currency, Ppm};
use lending::accrual::Part;
use lending::cost::CostMethod;
use lending::decision::{Assessment, Policy, Rule, Score};
use lending::modes::{Capability, PaysOut};
use lending::ports::Received;
use lending::ports::{
    Accepted, Assess, Bureau, Calendar, Catalogue, Consent, Documents, Facts, History, Known,
    Later, Lender, Moved, Movements, Notices, Parties, Payment, Reminders, Right, Risk, RiskAnswer,
    RiskAsk, Signals, Staff, Stores, Written,
};
use lending::ports::{Copy, Creation, Instalment, Made};
use lending::product::{Caps, Product, StoreRule, Terms};
use lending::schedule::DayCount;
use lending::{LendingInterestMethod, LendingProductKind, LendingRhythm, LendingTermUnit};

pub(crate) const PERSON: &str = "pty_01jv000000e00800000000000a";
pub(crate) const OTHER: &str = "pty_01jv000000e00800000000000g";
pub(crate) const COMPANY: &str = "pty_01jv000000e00800000000000j";

pub(crate) const WALLET: &str = "wal_01m8qedc00e008000000000001";

pub(crate) fn xaf() -> Currency {
    Currency::parse("XAF").unwrap()
}

pub(crate) fn ppm(parts: i32) -> Ppm {
    Ppm::new(parts).unwrap()
}

/// The product of the samples.
pub(crate) fn product(code: &str) -> Product {
    Product {
        code: code.to_owned(),
        version: 1,
        open: true,
        kind: LendingProductKind::Instalment,
        currency: xaf(),
        amount_min: 10_000,
        amount_max: 1_000_000,
        term_min: 3,
        term_max: 12,
        term_unit: LendingTermUnit::Months,
        rhythm: LendingRhythm::Monthly,
        interest: LendingInterestMethod::Declining,
        yearly_rate: ppm(240_000),
        fixed_fee: 0,
        markup: Ppm::ZERO,
        day_count: DayCount::Actual365,
        fees: Vec::new(),
        penalty_daily: ppm(1_000),
        penalty_cap: ppm(100_000),
        grace_days: 3,
        islamic: false,
        cancellation_days: 14,
        guarantor: lending::product::GuarantorNeed::None,
        min_age: 18,
        levels: vec![1, 2, 3],
        segments: vec!["retail".to_owned()],
        channels: ["app", "ussd", "business"].map(str::to_owned).to_vec(),
        questions: vec!["household".to_owned()],
        exposure_group: "personal".to_owned(),
        exposure_max: 5_000_000,
        interest_on_penalty: false,
        single_decision_max: 500_000,
        partial_repayment: true,
        advance_share: ppm(150_000),
        advance_max_days: 90,
    }
}

fn rule(field: &str, least: Option<i64>, most: Option<i64>, refuses: bool) -> Rule {
    Rule {
        field: field.to_owned(),
        least,
        most,
        reason: field.to_owned(),
        refuses,
    }
}

pub(crate) fn policy() -> Policy {
    Policy {
        version: 3,
        rules: vec![
            rule("age", Some(18), None, true),
            rule("bureau_defaults", None, Some(0), true),
            rule("net_income", Some(0), None, true),
            rule("months_as_customer", Some(3), None, false),
        ],
        max_share: 400_000,
        reason_count: 1,
    }
}

pub(crate) fn assessment() -> Assessment {
    Assessment {
        months_as_customer: 24,
        income: 1_000_000,
        spending: 300_000,
        elsewhere: 0,
        bureau_defaults: Some(0),
        rating: 3,
        score: Score::NotConfigured,
    }
}

pub(crate) fn terms() -> Terms {
    let dialled = Product {
        channels: vec!["ussd".to_owned()],
        ..product("dialled")
    };
    Terms {
        products: vec![product("classic"), dialled, product("second")],
        caps: Caps {
            yearly_cost_max: None,
            penalty_daily_max: ppm(5_000),
            penalty_cap: ppm(100_000),
            fees_max: ppm(100_000),
            cancellation_min_days: 7,
            interest_on_penalty: false,
        },
        cost_method: CostMethod::Effective,
        store_rules: vec![StoreRule {
            store: "iphone".to_owned(),
            cost_above: Some(ppm(360_000)),
            repaid_within_days: Some(60),
        }],
        majority_age: 18,
        lifetime_days: 30,
        first_due_min: 15,
        first_due_max: 45,
        exposure_limits: vec![(xaf(), 5_000_000)],
        policy: policy(),
        offer_days: 7,
        review_days: 30,
        allocation_order: [Part::Costs, Part::Penalty, Part::Interest, Part::Principal],
        protected: vec![(xaf(), 500)],
        provision_rates: [
            ppm(10_000),
            ppm(50_000),
            ppm(250_000),
            ppm(500_000),
            ppm(1_000_000),
        ],
        provision_review: ppm(100_000),
        reminder_plan: vec![-3, 0, 1, 3, 7, 15, 30, 60, 90],
        reminder_window: (480, 1_200),
        cancellation_return_days: 30,
        hardship_answer_days: 5,
        connected: false,
        capabilities: vec![
            Capability::PartialRepayment,
            Capability::EarlySettlementQuote,
        ],
        pays_out: PaysOut::WalletSystem,
        copy_seconds: 900,
        bureau_by_law: false,
        correction_days: 20,
        ussd_max_amount: 500_000,
        guarantor_wait_seconds: 86_400,
        guarantee_share: ppm(1_000_000),
        guarantor_reads_contract: true,
    }
}

fn facts(age: Option<u16>) -> Facts {
    Facts {
        active: true,
        age,
        level: 2,
        segments: vec!["retail".to_owned()],
    }
}

pub(crate) struct State {
    pub(crate) terms: Option<Terms>,
    pub(crate) facts: BTreeMap<String, Facts>,
    /// The persons who may act for the company.
    pub(crate) mandated: Vec<String>,
    pub(crate) store: Option<String>,
    /// Consent by purpose; a purpose without an entry gets no answer.
    pub(crate) consents: BTreeMap<&'static str, bool>,
    pub(crate) owns_target: Option<bool>,
    pub(crate) missing: Option<Vec<String>>,
    pub(crate) risk: Option<RiskAnswer>,
    pub(crate) bureau: Option<()>,
    pub(crate) history: Option<()>,
    pub(crate) takes_messages: bool,
    /// What was asked of the bureau and of the movements, and the messages sent.
    pub(crate) reports: Vec<ApplicationId>,
    pub(crate) reads: usize,
    pub(crate) messages: Vec<(ApplicationId, i32, Vec<String>)>,
    pub(crate) assessment: Option<Assessment>,
    /// Each request to `scoring`, by application and version.
    pub(crate) assessed: Vec<(ApplicationId, i32)>,
    pub(crate) related: Option<bool>,
    pub(crate) limit: Option<i64>,
    pub(crate) documents: bool,
    pub(crate) delivered: Vec<String>,
    pub(crate) today: Date,
    pub(crate) minute: u16,
    pub(crate) deceased: Option<bool>,
    pub(crate) reminders: Vec<(String, &'static str)>,
    pub(crate) telephone: Option<String>,
    pub(crate) signals: Vec<(&'static str, String)>,
    pub(crate) removals: Vec<LoanId>,
    /// The keys of the records sent to the bureau.
    pub(crate) records: Vec<String>,
    pub(crate) name: Option<String>,
    pub(crate) batches: BTreeMap<String, (PartyId, Money)>,
    /// The repayments that wait for their service step, and what was reported of them.
    pub(crate) waiting: BTreeMap<MovementId, Received>,
    pub(crate) reports_of_service: Vec<(MovementId, bool)>,
    /// What the lender says it has, what it answers to a new one, and how often it got one.
    pub(crate) lender_has: Option<Accepted>,
    pub(crate) lender_says: Option<Accepted>,
    pub(crate) lender_got: Vec<(String, i64)>,
    /// What the lender answers to a creation and to the question about it.
    pub(crate) creates: Option<Made>,
    pub(crate) made: Option<Made>,
    pub(crate) creations: Vec<Creation>,
    /// The loan at the lender, and how often it was asked for.
    pub(crate) copy: Option<Copy>,
    pub(crate) copied: usize,
    pub(crate) arrived: Option<bool>,
    /// The key and change of each provision movement.
    pub(crate) provisions: Vec<(String, i64)>,
    /// Every movement that was sent.
    pub(crate) sent: Vec<Payment>,
    /// What `movement` holds by key.
    pub(crate) movements: BTreeMap<String, Moved>,
    /// Whether `movement` answers, and how a new movement ends.
    pub(crate) answers: bool,
    pub(crate) next: Moved,
    /// The completed repayments.
    pub(crate) repayments: BTreeMap<MovementId, Received>,
    pub(crate) available: Option<i64>,
    pub(crate) mandates: Vec<String>,
    pub(crate) ended: Vec<String>,
}

#[derive(Clone)]
pub(crate) struct Fakes(Arc<Mutex<State>>);

impl Default for Fakes {
    fn default() -> Self {
        let parties = [(PERSON, Some(30)), (OTHER, Some(40)), (COMPANY, None)];
        Self(Arc::new(Mutex::new(State {
            terms: Some(terms()),
            facts: parties
                .map(|(party, age)| (party.to_owned(), facts(age)))
                .into(),
            mandated: vec![PERSON.to_owned()],
            store: Some("android".to_owned()),
            consents: [("bureau_request", true), ("credit_assessment", true)].into(),
            owns_target: Some(true),
            missing: Some(Vec::new()),
            risk: Some(RiskAnswer::Allow),
            bureau: Some(()),
            history: Some(()),
            takes_messages: true,
            reports: Vec::new(),
            reads: 0,
            messages: Vec::new(),
            assessment: Some(assessment()),
            assessed: Vec::new(),
            related: Some(false),
            limit: Some(1_000_000),
            documents: true,
            delivered: Vec::new(),
            today: date(2026, 12, 1),
            sent: Vec::new(),
            movements: BTreeMap::new(),
            answers: true,
            next: completed(date(2026, 12, 1)),
            repayments: BTreeMap::new(),
            available: Some(1_000_000),
            mandates: Vec::new(),
            ended: Vec::new(),
            minute: 600,
            deceased: Some(false),
            reminders: Vec::new(),
            provisions: Vec::new(),
            telephone: Some("+000 555 0101".to_owned()),
            signals: Vec::new(),
            removals: Vec::new(),
            records: Vec::new(),
            name: Some("Amina  Bello Sani".to_owned()),
            waiting: BTreeMap::new(),
            batches: BTreeMap::new(),
            reports_of_service: Vec::new(),
            lender_has: Some(Accepted::Absent),
            lender_says: Some(Accepted::Yes),
            lender_got: Vec::new(),
            creates: Some(made(&[50_000, 50_000])),
            made: Some(Made::Pending),
            creations: Vec::new(),
            copy: Some(copy()),
            copied: 0,
            arrived: Some(true),
        })))
    }
}

impl Fakes {
    pub(crate) fn get(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    pub(crate) fn change_terms(&self, change: impl FnOnce(&mut Terms)) {
        change(self.get().terms.as_mut().unwrap());
    }

    pub(crate) fn change_facts(&self, party: &str, change: impl FnOnce(&mut Facts)) {
        change(self.get().facts.get_mut(party).unwrap());
    }
}

impl Catalogue for Fakes {
    fn terms(&self) -> Later<'_, Option<Arc<Terms>>> {
        let terms = self.get().terms.clone().map(Arc::new);
        Box::pin(ready(terms))
    }
}

impl Parties for Fakes {
    fn deceased(&self, _: PartyId) -> Later<'_, Option<bool>> {
        Box::pin(ready(self.get().deceased))
    }
    fn name(&self, _: PartyId) -> Later<'_, Option<String>> {
        Box::pin(ready(self.get().name.clone()))
    }
    fn telephone(&self, _: PartyId) -> Later<'_, Option<String>> {
        Box::pin(ready(self.get().telephone.clone()))
    }
    fn facts(&self, party: PartyId) -> Later<'_, Option<Facts>> {
        let found = self.get().facts.get(&party.to_string()).cloned();
        Box::pin(ready(found))
    }

    fn check_right(&self, person: PartyId, _: PartyId, _: &'static str) -> Later<'_, Right> {
        let held = self.get().mandated.contains(&person.to_string());
        let right = if held {
            Right::Held
        } else {
            Right::Refused(parties::PartyError::NoRightToAct)
        };
        Box::pin(ready(right))
    }

    fn owns_target<'a>(&'a self, _: PartyId, _: &'a str) -> Later<'a, Option<bool>> {
        Box::pin(ready(self.get().owns_target))
    }

    fn missing_documents<'a>(
        &'a self,
        _: PartyId,
        _: &'a str,
        _: &'a [String],
    ) -> Later<'a, Option<Vec<String>>> {
        Box::pin(ready(self.get().missing.clone()))
    }
}

impl Consent for Fakes {
    fn given(&self, _: PartyId, purpose: &'static str) -> Later<'_, Option<bool>> {
        let given = self.get().consents.get(purpose).copied();
        Box::pin(ready(given))
    }
}

impl Risk for Fakes {
    fn decide(&self, _: RiskAsk) -> Later<'_, Option<RiskAnswer>> {
        Box::pin(ready(self.get().risk))
    }
}

impl Bureau for Fakes {
    fn submit_record<'a>(
        &'a self,
        loan: LoanId,
        _: PartyId,
        period: &'a str,
        number: u32,
        _: &'a str,
    ) -> Later<'a, Option<bool>> {
        let mut state = self.get();
        let key = format!("{loan}/{period}/{number}");
        state.records.push(key);
        Box::pin(ready(state.bureau.map(|()| true)))
    }

    fn request_report(&self, application: ApplicationId, _: PartyId) -> Later<'_, Option<()>> {
        let mut state = self.get();
        state.reports.push(application);
        Box::pin(ready(state.bureau))
    }

    fn remove_record<'a>(&'a self, loan: LoanId, _: PartyId, _: &'a str) -> Later<'a, Option<()>> {
        let mut state = self.get();
        state.removals.push(loan);
        Box::pin(ready(state.bureau))
    }
}

impl Signals for Fakes {
    fn raise(&self, code: &'static str, about: &str) {
        self.get().signals.push((code, about.to_owned()));
    }
}

impl History for Fakes {
    fn read(&self, _: PartyId) -> Later<'_, Option<()>> {
        let mut state = self.get();
        state.reads = state.reads.saturating_add(1);
        Box::pin(ready(state.history))
    }
}

impl Notices for Fakes {
    fn documents_missing<'a>(
        &'a self,
        application: ApplicationId,
        _: PartyId,
        number: i32,
        documents: &'a [String],
    ) -> Later<'a, bool> {
        let mut state = self.get();
        let taken = state.takes_messages;
        if taken {
            state
                .messages
                .push((application, number, documents.to_vec()));
        }
        Box::pin(ready(taken))
    }
}

impl Stores for Fakes {
    fn store(&self, _: DeviceId) -> Later<'_, Option<String>> {
        let store = self.get().store.clone();
        Box::pin(ready(store))
    }
}

impl Assess for Fakes {
    fn assess(
        &self,
        application: ApplicationId,
        version: i32,
        _: PartyId,
    ) -> Later<'_, Option<Assessment>> {
        let mut state = self.get();
        state.assessed.push((application, version));
        Box::pin(ready(state.assessment.clone()))
    }
}

impl Staff for Fakes {
    fn related(&self, _: StaffId, _: PartyId) -> Later<'_, Option<bool>> {
        Box::pin(ready(self.get().related))
    }

    fn limit(&self, _: StaffId) -> Later<'_, Option<i64>> {
        Box::pin(ready(self.get().limit))
    }
}

impl Documents for Fakes {
    fn text<'a>(&'a self, _: PartyId, sheet: &'a str) -> Later<'a, bool> {
        let mut state = self.get();
        state.delivered.push(format!("sms:{sheet}"));
        Box::pin(ready(state.documents))
    }

    fn guarantee<'a>(&'a self, _: PartyId, figures: &'a str) -> Later<'a, Option<String>> {
        kit_document::filled(&lending::forms::GUARANTEE, figures).unwrap();
        let written = self.get().documents.then(|| "guarantee-1".to_owned());
        Box::pin(ready(written))
    }

    fn make<'a>(
        &'a self,
        application: ApplicationId,
        _: &'a str,
        content: &'a str,
    ) -> Later<'a, Option<Written>> {
        for form in [lending::forms::FACT_SHEET, lending::forms::CONTRACT] {
            kit_document::filled(&form, content).unwrap();
        }
        let written = self.get().documents.then(|| Written {
            fact_sheet_ref: format!("sheet-{application}"),
            contract_ref: format!("contract-{application}"),
        });
        Box::pin(ready(written))
    }

    fn deliver<'a>(&'a self, _: PartyId, contract_ref: &'a str) -> Later<'a, bool> {
        let mut state = self.get();
        state.delivered.push(contract_ref.to_owned());
        Box::pin(ready(state.documents))
    }
}

impl Reminders for Fakes {
    fn remind<'a>(&'a self, key: &'a str, _: PartyId, template: &'static str) -> Later<'a, bool> {
        let mut state = self.get();
        state.reminders.push((key.to_owned(), template));
        Box::pin(ready(state.takes_messages))
    }
}

impl Calendar for Fakes {
    fn minute_of_day(&self, _: Instant) -> Option<u16> {
        Some(self.get().minute)
    }
    fn date_of(&self, _: Instant) -> Option<Date> {
        Some(self.get().today)
    }

    fn business(&self, date: Date) -> bool {
        !matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday)
    }
}

pub(crate) fn completed(on: Date) -> Moved {
    Moved::Completed {
        movement: MovementId::parse("mov_01m8qedc00e008000000000001").unwrap(),
        on,
    }
}

impl Movements for Fakes {
    fn submit(&self, payment: Payment) -> Later<'_, Option<Moved>> {
        let mut state = self.get();
        let moved = state.next.clone();
        state
            .movements
            .entry(payment.key.clone())
            .or_insert_with(|| moved.clone());
        state.sent.push(payment);
        Box::pin(ready(state.answers.then_some(moved)))
    }

    fn enquire<'a>(&'a self, key: &'a str) -> Later<'a, Option<Known>> {
        let state = self.get();
        let known = state
            .movements
            .get(key)
            .map_or(Known::Absent, |moved| Known::Is(moved.clone()));
        Box::pin(ready(state.answers.then_some(known)))
    }

    fn provision<'a>(&'a self, key: &'a str, change: Money) -> Later<'a, Option<Moved>> {
        let mut state = self.get();
        let moved = state.next.clone();
        state.movements.insert(key.to_owned(), moved.clone());
        state
            .provisions
            .push((key.to_owned(), change.minor_units()));
        Box::pin(ready(state.answers.then_some(moved)))
    }

    fn batch<'a>(&'a self, batch: &'a str) -> Later<'a, Option<Option<(PartyId, Money)>>> {
        let state = self.get();
        let found = state.batches.get(batch).copied();
        Box::pin(ready(state.answers.then_some(found)))
    }

    fn reserved(&self, movement: MovementId) -> Later<'_, Option<Option<Received>>> {
        let state = self.get();
        let found = state.waiting.get(&movement).cloned();
        Box::pin(ready(state.answers.then_some(found)))
    }

    fn report(&self, movement: MovementId, captured: bool) -> Later<'_, Option<()>> {
        let mut state = self.get();
        state.reports_of_service.push((movement, captured));
        Box::pin(ready(state.answers.then_some(())))
    }

    fn arrived<'a>(&'a self, _: &'a str, _: Money) -> Later<'a, Option<bool>> {
        Box::pin(ready(self.get().arrived))
    }

    fn repayment(&self, movement: MovementId) -> Later<'_, Option<Option<Received>>> {
        let state = self.get();
        let found = state.repayments.get(&movement).cloned();
        Box::pin(ready(state.answers.then_some(found)))
    }

    fn available<'a>(&'a self, _: &'a str) -> Later<'a, Option<i64>> {
        Box::pin(ready(self.get().available))
    }

    fn put_mandate<'a>(
        &'a self,
        key: &'a str,
        _: LoanId,
        _: &'a str,
        _: bool,
    ) -> Later<'a, Option<String>> {
        let mut state = self.get();
        state.mandates.push(key.to_owned());
        Box::pin(ready(state.answers.then(|| "mandate-1".to_owned())))
    }

    fn end_mandate<'a>(&'a self, mandate: &'a str) -> Later<'a, Option<()>> {
        let mut state = self.get();
        state.ended.push(mandate.to_owned());
        Box::pin(ready(state.answers.then_some(())))
    }
}

fn instalments(principals: &[i64]) -> Vec<Instalment> {
    let first = date(2026, 12, 31);
    let days = (0_i64..).map(|n| first.saturating_add(jiff::Span::new().months(n)));
    let one = |(principal, due_on): (&i64, Date)| Instalment {
        due_on,
        principal: *principal,
        interest: 1_000,
        fees: 0,
        penalty: 0,
        paid: 0,
    };
    principals.iter().zip(days).map(one).collect()
}

/// A loan that the lender has made with these principals and 1000 interest for each.
pub(crate) fn made(principals: &[i64]) -> Made {
    Made::Created {
        reference: "lender-1".to_owned(),
        instalments: instalments(principals),
    }
}

/// The loan as the lender keeps it at the start of the tests.
pub(crate) fn copy() -> Copy {
    Copy {
        currency: "XAF".to_owned(),
        state: "active".to_owned(),
        principal_left: 100_000,
        interest_due: 0,
        penalty_due: 0,
        days_late: 0,
        settlement: Some(100_300),
        instalments: instalments(&[50_000, 50_000]),
        as_of: 1_796_115_540_000,
    }
}

impl Lender for Fakes {
    fn create(&self, ask: Creation) -> Later<'_, Option<Made>> {
        let mut state = self.get();
        state.creations.push(ask);
        Box::pin(ready(state.creates.clone()))
    }

    fn made(&self, _: LoanId) -> Later<'_, Option<Made>> {
        Box::pin(ready(self.get().made.clone()))
    }

    fn copy<'a>(&'a self, _: &'a str, _: Date) -> Later<'a, Option<Copy>> {
        let mut state = self.get();
        state.copied = state.copied.saturating_add(1);
        Box::pin(ready(state.copy.clone()))
    }

    fn repay<'a>(&'a self, key: &'a str, _: &'a str, amount: Money) -> Later<'a, Option<Accepted>> {
        let mut state = self.get();
        state
            .lender_got
            .push((key.to_owned(), amount.minor_units()));
        state.lender_has = state.lender_says.or(Some(Accepted::Pending));
        Box::pin(ready(state.lender_says))
    }

    fn repaid<'a>(&'a self, _: &'a str) -> Later<'a, Option<Accepted>> {
        Box::pin(ready(self.get().lender_has))
    }
}
