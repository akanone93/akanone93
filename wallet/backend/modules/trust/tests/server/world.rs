// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, the module over it, and parts that answer as told.

use core::fmt::Write as _;
use core::future::{Future, ready};
use core::time::Duration;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kit_contract::{
    Admitted, Approved, Assurance, Base64, Call, Caller, Channel, Code, Declared, Device, Halt,
    Halted, Hash, PersonalText, Principal, Refusal, Session, Signed, Strength, UuidText,
};
use kit_db::Context;
use kit_ids::{
    ApprovalId, CellId, DeviceId, Instant, PartyId, SeededRandom, SessionId, StaffId, StopOrderId,
};
use kit_testdb::TestDb;
use tokio::sync::{Barrier, Notify};
use trust::{
    Attention, Enforcer, Keys, LiftContent, LiftProof, PhoneStanding, Ports, ServiceLevel,
    Settings, SignedOrder, StepDone, StepOrder, Timing, TrustModule, TrustPointCode, TrustStep,
};

pub(crate) const PERSON: &str = "pty_01jv000000e00800000000000a";
pub(crate) const OTHER: &str = "pty_01jv000000e00800000000000g";
pub(crate) const PHONE: &str = "dev_01m8qedc00e008000000000001";
pub(crate) const PHONE_2: &str = "dev_01m8qedc00e008000000000002";
pub(crate) const STAFF: &str = "stf_01jv000000e00800000000000b";
pub(crate) const SECOND: &str = "stf_01jv000000e00800000000000h";
pub(crate) const NUMBER: &str = "+251911000000";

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
}

pub(crate) struct Stub {
    state: Mutex<State>,
    pub(crate) paused: Notify,
    pub(crate) release: Notify,
}

/// Bytes as the database reads them.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing into a string cannot fail.
        write!(text, "{byte:02x}").ok();
        text
    })
}

pub(crate) fn party(text: &str) -> PartyId {
    PartyId::parse(text).unwrap()
}

pub(crate) fn order() -> SignedOrder {
    SignedOrder {
        id: StopOrderId::parse("stp_01m8qedc00e008000000000001").unwrap(),
        bytes: Base64::parse("c2lnbmVk").unwrap(),
    }
}

pub(crate) fn at(text: &str) -> Instant {
    Instant::parse(text).unwrap()
}

impl Stub {
    fn new() -> Self {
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
        };
        Self {
            state: Mutex::new(state),
            paused: Notify::new(),
            release: Notify::new(),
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

impl Ports for Stub {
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

/// Who asks and what they have shown.
#[derive(Clone, Copy)]
pub(crate) struct Who {
    pub(crate) role: Caller,
    pub(crate) party: Option<&'static str>,
    pub(crate) phone: Option<&'static str>,
    pub(crate) channel: Channel,
    pub(crate) approval: Option<(Strength, u32)>,
}

pub(crate) const OWNER: Who = Who {
    role: Caller::Customer,
    party: Some(PERSON),
    phone: Some(PHONE),
    channel: Channel::App,
    approval: None,
};

impl Who {
    pub(crate) fn approving(mut self, number: u32) -> Self {
        self.approval = Some((Strength::Approve, number));
        self
    }
    pub(crate) fn plus(mut self, number: u32) -> Self {
        self.approval = Some((Strength::ApprovePlus, number));
        self
    }
    pub(crate) fn on(mut self, phone: &'static str) -> Self {
        self.phone = Some(phone);
        self
    }
}

static KEYS: AtomicU32 = AtomicU32::new(1);

pub(crate) fn key() -> UuidText {
    let next = KEYS.fetch_add(1, Ordering::SeqCst);
    UuidText::parse(&format!("00000000-0000-4000-8000-{next:012}")).unwrap()
}

fn call(principal: Principal, key: UuidText) -> Call {
    Call::new(principal, at("2030-01-01T00:00:00.000Z")).with_key(key)
}

fn cell() -> CellId {
    CellId::parse("cel_01m8qedc00e008000000000001").unwrap()
}

fn code_of(refused: kit_errors::GeneralError) -> String {
    let text = refused.to_string();
    text.split(' ').next().unwrap_or_default().to_owned()
}

pub(crate) fn person<O: Declared>(who: Who, key: UuidText) -> Result<Admitted<O>, String> {
    let digest = Hash::parse(&"ab".repeat(32)).unwrap();
    let principal = match who.party {
        None => Principal::nobody(cell(), who.channel, who.role).unwrap(),
        Some(whom) => {
            let session = SessionId::parse("ses_01m8qedc00e008000000000001").unwrap();
            let session = Session::proven(session, party(whom), digest.clone());
            let approval = who.approval.map(|(strength, number)| {
                let id = format!("apr_01m8qedc00e00800000000{number:04}");
                let act = O::OPERATION.acts.first().copied().unwrap_or("another_act");
                Approved::proven(
                    ApprovalId::parse(&id).unwrap(),
                    strength,
                    Code::parse(act).unwrap(),
                    digest,
                )
            });
            Principal::person(cell(), who.channel, who.role, session, approval).unwrap()
        }
    };
    let principal = match who.phone {
        Some(phone) => principal.on_device(Device {
            id: DeviceId::parse(phone).unwrap(),
            assurance: Assurance::Al3,
        }),
        None => principal,
    };
    Admitted::check(&call(principal, key)).map_err(code_of)
}

pub(crate) fn staff<O: Declared>(permission: &str, two: bool) -> Result<Admitted<O>, String> {
    let signed = Signed::proven(
        StaffId::parse(STAFF).unwrap(),
        [Code::parse(permission).unwrap()],
    );
    let signed = if two {
        signed
            .proven_twice(StaffId::parse(SECOND).unwrap())
            .unwrap()
    } else {
        signed
    };
    let signed = signed.with_reason(PersonalText::new("checked in person".to_owned()));
    let principal = Principal::staff(cell(), signed);
    Admitted::check(&call(principal, key())).map_err(code_of)
}

/// The code of a refusal.
pub(crate) fn halt<E: kit_contract::ContractError>(halt: Halt<E>) -> String {
    match halt {
        Halt::Module(error) => halted(Refusal::Module(error).into()),
        Halt::Passed(refused) => halted(Halted::Refused(refused)),
        Halt::Unknown(unresolved) => format!("unknown {}", unresolved.code()),
    }
}

pub(crate) fn halted(halted: Halted) -> String {
    match halted {
        Halted::Refused(refused) => refused.failure.code().to_string(),
        Halted::Unknown(unresolved) => format!("unknown {}", unresolved.code()),
    }
}

pub(crate) fn timing() -> Timing {
    Timing {
        step: Duration::from_millis(600),
        point: Duration::from_millis(200),
        question: Duration::from_millis(600),
        helper: Duration::from_millis(700),
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) stub: Arc<Stub>,
    pub(crate) module: TrustModule<Stub>,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(trust::MIGRATIONS).await;
        let stub = Arc::new(Stub::new());
        let module = module(&stub);
        Self { db, stub, module }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("trust", "stf_1")
    }

    pub(crate) fn ask(&self, question: &str) -> String {
        self.db.ask(question).trim().to_owned()
    }

    /// Changes rows past every guard, to set a situation up.
    pub(crate) fn force(&self, table: &str, statement: &str) {
        let _ = self.db.ask(&format!(
            "ALTER TABLE trust.{table} DISABLE TRIGGER USER; {statement};
             ALTER TABLE trust.{table} ENABLE TRIGGER USER;"
        ));
    }

    /// Every table of the module as it was at the start.
    pub(crate) fn reset(&self) {
        const TABLES: [&str; 8] = [
            "protection",
            "stop_step",
            "stop_code",
            "helper_try",
            "unsigned_stop",
            "used_approval",
            "put_off",
            "request",
        ];
        let off = TABLES
            .map(|t| format!("ALTER TABLE trust.{t} DISABLE TRIGGER USER;"))
            .concat();
        let on = TABLES
            .map(|t| format!("ALTER TABLE trust.{t} ENABLE TRIGGER USER;"))
            .concat();
        let all = TABLES.map(|t| format!("trust.{t}")).join(", ");
        let _ = self.db.ask(&format!("{off} TRUNCATE {all}; {on}"));
    }

    /// The waiting time of a running lift has passed.
    pub(crate) fn pass_time(&self) {
        self.force(
            "protection",
            "UPDATE trust.protection SET lift_at = now() - interval '1 s',
             lift_next_at = now() - interval '1 s',
             unsettled_until = least(unsettled_until, now() - interval '1 s')
             WHERE stop_state = 'lifting'",
        );
    }

    /// Every step that waits for its next attempt is due.
    pub(crate) fn due(&self) {
        self.force(
            "stop_step",
            "UPDATE trust.stop_step SET next_at = now() WHERE state = 'repeating'",
        );
    }

    /// `state` of each step of the present stop, as `step:state`.
    pub(crate) fn steps(&self) -> String {
        self.ask(
            "SELECT string_agg(s.step || ':' || s.state, ' ' ORDER BY s.step)
             FROM trust.stop_step AS s JOIN trust.protection AS p USING (party_id, stop_no)",
        )
    }

    pub(crate) fn state(&self) -> String {
        self.ask("SELECT string_agg(stop_state, ',') FROM trust.protection")
    }

    /// The kinds of the events written so far.
    pub(crate) fn events(&self) -> String {
        self.ask("SELECT string_agg(kind, ' ' ORDER BY id) FROM trust.kit_outbox")
    }
}

pub(crate) fn module(stub: &Arc<Stub>) -> TrustModule<Stub> {
    TrustModule::new(
        Arc::clone(stub),
        Arc::new(SeededRandom::new(7)),
        Keys::new(&[3; 32]),
        timing(),
    )
}

/// Who has signed nothing in, on the own phone.
pub(crate) fn signed_out() -> Who {
    Who {
        party: None,
        ..OWNER
    }
}

/// The evidence of a proof that reached an enforcer.
pub(crate) fn evidence_of(
    proof: &LiftProof,
) -> (Option<PartyId>, Option<DeviceId>, Option<ApprovalId>) {
    (proof.person, proof.device, proof.approval)
}
