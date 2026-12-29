// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Parts that answer as told.

use core::future::{Future, ready};
use core::time::Duration;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kit_contract::{EntityRef, Language, Principal, Token, UuidText};
use kit_ids::{DeviceId, FraudReportId, Instant, MovementId, PartyId, QuoteId, StaffId};
use kit_money::Currency;
use tokio::sync::{Barrier, Notify};
use trust::{
    Attention, ChangeContent, Enforcer, LiftContent, LiftProof, NoticeLimits, PartyStanding,
    PaymentFacts, PhoneStanding, Ports, ProtectionOrder, Protective, QuoteFacts, ReportAction,
    ReportDone, ReportOrder, ReportPorts, ReportSettings, ServiceLevel, Settings, StepDone,
    StepOrder, TrustPointCode, TrustStep, TrustWarningCode, WarningRecord,
};

use crate::world::{NUMBER, PERSON, at, order, party};

/// What the other parts answer.
pub(crate) struct State {
    pub(crate) settings: Option<Settings>,
    pub(crate) level: Option<ServiceLevel>,
    pub(crate) signed_by: Option<PartyId>,
    pub(crate) source: Option<String>,
    pub(crate) standing: Option<PhoneStanding>,
    pub(crate) face: Option<bool>,
    pub(crate) confirms: Option<bool>,
    pub(crate) asked: Vec<LiftContent>,
    /// Steps that get no answer, for every party or for one.
    pub(crate) silent: BTreeSet<(Option<PartyId>, &'static str)>,
    pub(crate) answers: BTreeMap<&'static str, StepDone>,
    /// What happened, in order: the steps sent and the lifts handed over.
    pub(crate) log: Vec<String>,
    pub(crate) orders: Vec<StepOrder>,
    pub(crate) risk: Option<bool>,
    pub(crate) watch: Option<bool>,
    pub(crate) proofs: Vec<(Enforcer, LiftProof)>,
    /// While set, a lift waits for `release`.
    pub(crate) pause: bool,
    pub(crate) floods: Vec<String>,
    pub(crate) points: BTreeMap<&'static str, Option<Attention>>,
    /// Payments and exits answer only when both calls are under way.
    pub(crate) together: Option<Arc<Barrier>>,
    pub(crate) protective: Option<Protective>,
    pub(crate) floor: Option<Duration>,
    /// What the register says of a party that is not an ordinary adult of level 2.
    pub(crate) parties: BTreeMap<PartyId, Option<PartyStanding>>,
    pub(crate) confirms_change: Option<bool>,
    pub(crate) changes: Vec<ChangeContent>,
    pub(crate) protected: Option<bool>,
    pub(crate) protections: Vec<ProtectionOrder>,
    pub(crate) quotes: Option<BTreeMap<QuoteId, QuoteFacts>>,
    /// The quotes of the reported payments; nothing while the program does not say.
    pub(crate) reported_quotes: Option<Vec<QuoteId>>,
    pub(crate) pass: Option<Token>,
    pub(crate) recorded: Option<bool>,
    pub(crate) records: Vec<WarningRecord>,
    pub(crate) warning_pause: Option<Duration>,
    pub(crate) languages: Option<Vec<Language>>,
    pub(crate) payments: Option<u64>,
    pub(crate) told: Vec<(u64, u64)>,
    pub(crate) notices: Option<NoticeLimits>,
    pub(crate) reports: Reports,
}

pub(crate) const ADULT: PartyStanding = PartyStanding {
    person: true,
    level: 2,
    minor: false,
    restricted: false,
};

pub(crate) struct Stub {
    pub(crate) state: Mutex<State>,
    pub(crate) paused: Notify,
    pub(crate) release: Notify,
    /// The end that `risk` gives a kept amount: a little less than a day from now.
    pub(crate) day_from_now: AtomicI64,
}

impl Stub {
    pub(crate) fn new() -> Self {
        let long_ago = PhoneStanding {
            registered_at: at("2020-01-01T00:00:00.000Z"),
            cooling_off: false,
            quiet: false,
        };
        let state = State {
            settings: Some(Settings::default()),
            level: Some(ServiceLevel::Normal),
            signed_by: Some(party(PERSON)),
            source: Some("198.51.100.7".to_owned()),
            standing: Some(long_ago),
            face: Some(true),
            confirms: Some(true),
            asked: Vec::new(),
            silent: BTreeSet::new(),
            answers: BTreeMap::new(),
            log: Vec::new(),
            orders: Vec::new(),
            risk: Some(true),
            watch: Some(true),
            proofs: Vec::new(),
            pause: false,
            floods: Vec::new(),
            points: BTreeMap::new(),
            together: None,
            protective: Some(Protective {
                loosen_wait: Duration::from_hours(24),
                trusted_min_level: 2,
                trusted_for: 5,
                currency: Currency::parse("ETB").unwrap(),
            }),
            floor: Some(Duration::ZERO),
            parties: BTreeMap::new(),
            confirms_change: Some(true),
            changes: Vec::new(),
            protected: Some(true),
            protections: Vec::new(),
            quotes: Some(BTreeMap::new()),
            reported_quotes: None,
            pass: Some(Token::parse("pass-of-the-phone").unwrap()),
            recorded: Some(true),
            records: Vec::new(),
            warning_pause: Some(Duration::from_secs(10)),
            languages: Some(vec![
                Language::parse("am").unwrap(),
                Language::parse("en").unwrap(),
            ]),
            payments: None,
            told: Vec::new(),
            reports: Reports::default(),
            notices: Some(NoticeLimits {
                most: 2,
                life: Duration::from_hours(30 * 24),
            }),
        };
        Self {
            state: Mutex::new(state),
            paused: Notify::new(),
            release: Notify::new(),
            day_from_now: AtomicI64::new(0),
        }
    }

    /// Every part answers as at the start.
    pub(crate) fn restore(&self) {
        let fresh = Self::new().state.into_inner();
        *self.state() = fresh.unwrap_or_else(PoisonError::into_inner);
    }

    /// The owner of this point says that it needs attention.
    pub(crate) fn need(&self, point: &'static str) {
        let attention = Attention {
            needed: true,
            since: None,
            reference: None,
        };
        self.state().points.insert(point, Some(attention));
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What the parts that a report asks answer.
pub(crate) struct Reports {
    pub(crate) settings: Option<ReportSettings>,
    /// `movement`; `None` where it is silent.
    pub(crate) payments: Option<BTreeMap<MovementId, PaymentFacts>>,
    /// Every order, as it came.
    pub(crate) acts: Vec<ReportOrder>,
    /// Steps that get no answer; `all` for every one.
    pub(crate) silent: BTreeSet<&'static str>,
    pub(crate) proved: Option<bool>,
    /// What `risk` answers to keeping; `None` keeps what was asked for, for a day.
    pub(crate) kept: Option<ReportDone>,
    pub(crate) ended: Option<bool>,
    /// The parties that the member of staff is related to; `None` where nobody knows.
    pub(crate) related: Option<BTreeSet<PartyId>>,
}

impl Default for Reports {
    fn default() -> Self {
        Self {
            settings: Some(ReportSettings::default()),
            payments: Some(BTreeMap::new()),
            acts: Vec::new(),
            silent: BTreeSet::new(),
            proved: Some(true),
            kept: None,
            ended: Some(true),
            related: Some(BTreeSet::new()),
        }
    }
}

/// An ID that the same key gets again.
fn made(prefix: &str, key: &str) -> EntityRef {
    let number = key.bytes().fold(7_u64, |sum, b| {
        sum.wrapping_mul(31).wrapping_add(u64::from(b))
    });
    let id = format!("{prefix}_01m8qedc00e008{:012}", number % 1_000_000_000_000);
    EntityRef::parse(&id).unwrap()
}

impl ReportPorts for Stub {
    fn report_settings(&self) -> impl Future<Output = Option<ReportSettings>> + Send {
        ready(self.state().reports.settings)
    }
    fn payment(&self, id: MovementId) -> impl Future<Output = Option<Option<PaymentFacts>>> + Send {
        let state = self.state();
        let all = state.reports.payments.as_ref();
        ready(all.map(|all| all.get(&id).cloned()))
    }
    fn act(&self, order: &ReportOrder) -> impl Future<Output = Option<ReportDone>> + Send {
        let kept;
        let answered = {
            let mut state = self.state();
            state.reports.acts.push(order.clone());
            kept = state.reports.kept.clone();
            let silent = &state.reports.silent;
            !silent.contains("all") && !silent.contains(order.action.step())
        };
        ready(answered.then(|| match order.action {
            ReportAction::Case => ReportDone::Referenced(made("cas", &order.key)),
            ReportAction::Dispute => ReportDone::Referenced(made("dsp", &order.key)),
            ReportAction::Keep => kept.unwrap_or_else(|| ReportDone::Kept {
                restriction: UuidText::parse("00000000-0000-4000-8000-000000000077").unwrap(),
                amount: order.amount.unwrap(),
                ends_at:
                    Instant::from_unix_millis(self.day_from_now.load(Ordering::SeqCst)).unwrap(),
            }),
            _ => ReportDone::Done,
        }))
    }
    fn ended(&self, _: FraudReportId) -> impl Future<Output = Option<bool>> + Send {
        ready(self.state().reports.ended)
    }
    fn caller_proved(&self, _: StaffId, _: PartyId) -> impl Future<Output = Option<bool>> + Send {
        ready(self.state().reports.proved)
    }
    fn staff_related(&self, _: StaffId, who: PartyId) -> impl Future<Output = Option<bool>> + Send {
        let state = self.state();
        ready(state.reports.related.as_ref().map(|all| all.contains(&who)))
    }
}

impl Ports for Stub {
    fn notice_limits(&self) -> impl Future<Output = Option<NoticeLimits>> + Send {
        ready(self.state().notices)
    }
    fn quote(&self, quote: QuoteId) -> impl Future<Output = Option<Option<QuoteFacts>>> + Send {
        let quotes = self.state().quotes.clone();
        ready(quotes.map(|all| all.get(&quote).cloned()))
    }
    fn pass_of(&self, _: &Principal) -> impl Future<Output = Option<Token>> + Send {
        ready(self.state().pass.clone())
    }
    fn record_answer(&self, record: &WarningRecord) -> impl Future<Output = Option<bool>> + Send {
        ready({
            let mut state = self.state();
            state.records.push(record.clone());
            state.recorded
        })
    }
    fn quotes_of(&self, _: &[MovementId]) -> impl Future<Output = Option<Vec<QuoteId>>> + Send {
        ready(self.state().reported_quotes.clone())
    }
    fn warning_pause(&self, _: TrustWarningCode) -> impl Future<Output = Option<Duration>> + Send {
        ready(self.state().warning_pause)
    }
    fn languages(&self) -> impl Future<Output = Option<Vec<Language>>> + Send {
        ready(self.state().languages.clone())
    }
    fn warning_share(&self) -> impl Future<Output = Option<u32>> + Send {
        ready(Some(200))
    }
    fn payments_today(&self) -> impl Future<Output = Option<u64>> + Send {
        ready(self.state().payments)
    }
    fn warnings_too_common(
        &self,
        warned: u64,
        payments: u64,
    ) -> impl Future<Output = Option<bool>> + Send {
        self.state().told.push((warned, payments));
        ready(Some(true))
    }
    fn protective(&self) -> impl Future<Output = Option<Protective>> + Send {
        ready(self.state().protective)
    }
    fn first_payment_floor(&self, _: PartyId) -> impl Future<Output = Option<Duration>> + Send {
        ready(self.state().floor)
    }
    fn party_standing(&self, party: PartyId) -> impl Future<Output = Option<PartyStanding>> + Send {
        ready(
            self.state()
                .parties
                .get(&party)
                .copied()
                .unwrap_or(Some(ADULT)),
        )
    }
    fn confirms_change(&self, ask: &ChangeContent) -> impl Future<Output = Option<bool>> + Send {
        ready({
            let mut state = self.state();
            state.changes.push(ask.clone());
            state.confirms_change
        })
    }
    fn protect(&self, order: &ProtectionOrder) -> impl Future<Output = Option<bool>> + Send {
        ready({
            let mut state = self.state();
            state.protections.push(order.clone());
            state.protected
        })
    }
    fn settings(&self) -> impl Future<Output = Option<Settings>> + Send {
        ready(self.state().settings)
    }
    fn service_level(&self) -> impl Future<Output = Option<ServiceLevel>> + Send {
        ready(self.state().level)
    }
    fn signed_by(&self, _: &Principal) -> impl Future<Output = Option<PartyId>> + Send {
        ready(self.state().signed_by)
    }
    fn source_of(&self, _: &Principal) -> impl Future<Output = Option<String>> + Send {
        ready(self.state().source.clone())
    }
    fn party_of_number(&self, number: &str) -> impl Future<Output = Option<PartyId>> + Send {
        ready((number == NUMBER).then(|| party(PERSON)))
    }
    fn party_of_identity(
        &self,
        number: &str,
        born: &str,
        suffix: &str,
    ) -> impl Future<Output = Option<PartyId>> + Send {
        ready((number == NUMBER && born == "1990-01-02" && suffix == "4711").then(|| party(PERSON)))
    }
    fn phone_standing(
        &self,
        _: PartyId,
        _: DeviceId,
    ) -> impl Future<Output = Option<PhoneStanding>> + Send {
        ready(self.state().standing)
    }
    fn face_checked(&self, _: PartyId, _: &str) -> impl Future<Output = Option<bool>> + Send {
        ready(self.state().face)
    }
    fn confirms_lift(&self, ask: &LiftContent) -> impl Future<Output = Option<bool>> + Send {
        ready({
            let mut state = self.state();
            state.asked.push(ask.clone());
            state.confirms
        })
    }
    async fn carry_out(&self, step: &StepOrder) -> Option<StepDone> {
        let name = step.step.code();
        let (silent, answer, together) = {
            let mut state = self.state();
            state.log.push(name.to_owned());
            state.orders.push(step.clone());
            let silent = state.silent.contains(&(None, name))
                || state.silent.contains(&(Some(step.party), name));
            let answer = state.answers.get(name).cloned();
            (silent, answer, state.together.clone())
        };
        let ordered = matches!(step.step, TrustStep::Payments | TrustStep::Exits);
        if let Some(together) = together.filter(|_| ordered) {
            together.wait().await;
        }
        if silent {
            return core::future::pending().await;
        }
        Some(answer.unwrap_or_else(|| match step.step {
            TrustStep::Exits => StepDone::Ordered(order()),
            _ => StepDone::Done,
        }))
    }
    async fn lift(&self, enforcer: Enforcer, proof: &LiftProof) -> Option<bool> {
        let pause = {
            let mut state = self.state();
            state.log.push(format!("lift {enforcer:?}"));
            state.proofs.push((enforcer, proof.clone()));
            state.pause && enforcer == Enforcer::Risk
        };
        if pause {
            self.paused.notify_one();
            self.release.notified().await;
        }
        let state = self.state();
        match enforcer {
            Enforcer::Risk => state.risk,
            Enforcer::Watch => state.watch,
        }
    }
    async fn report_flood(&self, source: &str) {
        self.state().floods.push(source.to_owned());
    }
    async fn attention(
        &self,
        _: PartyId,
        _: Option<DeviceId>,
        point: TrustPointCode,
    ) -> Option<Attention> {
        let found = self.state().points.get(point.code()).cloned();
        match found {
            Some(Some(attention)) => Some(attention),
            // A part that never answers.
            Some(None) => core::future::pending().await,
            None => Some(Attention {
                needed: false,
                since: None,
                reference: None,
            }),
        }
    }
}
