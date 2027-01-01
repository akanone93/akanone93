// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, and parts of the system that answer as told.

#![allow(clippy::as_conversions, reason = "the stand-in hash of a test")]
#![allow(
    clippy::unused_async_trait_impl,
    reason = "the parts of a test answer at once"
)]

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use kit_contract::EntityRef;
use kit_contract::shared::queue::QueueKind;
use kit_contract::{
    Admitted, Call, Code, Declared, Masked, Module, PersonalText, Principal, Refused, Signed,
    StaffSigned, UuidText,
};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_flow::{Boundaries, StopAt};
use kit_ids::MovementId;
use kit_ids::{CellId, FixedClock, Instant, PartyId, SeededRandom, StaffChangeId, StaffId};
use kit_money::Currency;
use kit_testdb::TestDb;
use operations::{
    Account, ActFault, ActionCall, AdjustmentLine, Books, Criterion, DecisionCall, Down, Help,
    HelpFact, OpsEntry, OpsMatch, OpsModule, OpsSection, PeerFault, Peers, Record, Root, StaffAct,
    StaffOutcome, System, SystemValue, Visibility,
};

pub(crate) const ME: &str = "stf_01m8qedc00e008000000000001";
pub(crate) const OTHER: &str = "stf_01m8qedc00e008000000000002";
pub(crate) const CHANGE: &str = "chg_01m8qedc00e008000000000001";
pub(crate) const THIRD: &str = "stf_01m8qedc00e008000000000003";
pub(crate) const PARTY: &str = "pty_01m8qedc00e008000000000001";

/// What the other parts answer, and what they were told.
#[derive(Default)]
pub(crate) struct Others {
    /// `ops.exportMaxRows`, if a test needs another.
    pub(crate) max_rows: Mutex<Option<u32>>,
    /// What the parts report for the package of the maker.
    pub(crate) facts: Mutex<Vec<HelpFact>>,
    /// Values of every system page, beside the usual one.
    pub(crate) shown: Mutex<Vec<SystemValue>>,
    pub(crate) found: Mutex<usize>,
    pub(crate) protected: Mutex<bool>,
    pub(crate) down: Mutex<bool>,
    pub(crate) outdated: Mutex<bool>,
    pub(crate) protected_down: Mutex<bool>,
    pub(crate) unit: Mutex<Option<&'static str>>,
    pub(crate) alerts: Mutex<Vec<&'static str>>,
    pub(crate) state: Mutex<String>,
    pub(crate) lost: Mutex<u32>,
    pub(crate) refuse: Mutex<bool>,
    pub(crate) asked: Mutex<Vec<String>>,
    pub(crate) role: Mutex<Option<&'static str>>,
    /// Roles of single persons; the others have `role`.
    pub(crate) roles: Mutex<Vec<(&'static str, &'static str)>>,
    pub(crate) roots: Mutex<Option<Vec<Root>>>,
    pub(crate) watched: Mutex<Vec<Record>>,
    pub(crate) sheet: Mutex<Option<usize>>,
    pub(crate) absent: Mutex<bool>,
    pub(crate) counter: Mutex<bool>,
    pub(crate) due: Mutex<Vec<&'static str>>,
    pub(crate) personal: Mutex<bool>,
    pub(crate) live: Mutex<bool>,
    pub(crate) probes: Mutex<Vec<String>>,
    pub(crate) test_cell: Mutex<bool>,
    pub(crate) balance: Mutex<Option<i64>>,
    pub(crate) refundable: Mutex<bool>,
    /// What `risk` answers for an act of staff: allow if not set, `Err` for no answer.
    pub(crate) risk: Mutex<Option<Result<StaffOutcome, Down>>>,
    pub(crate) judged: Mutex<Vec<String>>,
    pub(crate) no_case: Mutex<bool>,
    pub(crate) classes: Mutex<Vec<i16>>,
}

pub(crate) const HOUSE: &str = "00000000-0000-4000-8000-000000000001";
pub(crate) const WALLET: &str = "00000000-0000-4000-8000-000000000002";

impl Books for Others {
    async fn accounts(
        &self,
        _: &Principal,
        _: Currency,
        lines: &[AdjustmentLine],
    ) -> Result<Vec<Account>, PeerFault> {
        Ok(lines
            .iter()
            .map(|line| {
                let house = line.account == HOUSE;
                let before = if house {
                    10_000
                } else {
                    self.balance.lock().unwrap().unwrap_or(10_000)
                };
                Account {
                    code: if house { "5400" } else { "2000" }.to_owned(),
                    party: (!house).then(|| PartyId::parse(PARTY).unwrap()),
                    before,
                    after: if line.debit {
                        before - line.amount
                    } else {
                        before + line.amount
                    },
                    may_overdraw: house,
                }
            })
            .collect())
    }

    async fn better_correction(
        &self,
        _: &Principal,
        _: &str,
        _: &[EntityRef],
    ) -> Result<Option<Code>, Down> {
        let fits = *self.refundable.lock().unwrap();
        Ok(fits.then(|| Code::parse("movement.Refund").unwrap()))
    }

    async fn proof_difference(&self, _: &Principal, _: &[EntityRef]) -> Result<bool, Down> {
        Ok(true)
    }

    async fn case_exists(&self, _: &Principal, _: &str) -> Result<bool, Down> {
        Ok(!*self.no_case.lock().unwrap())
    }

    async fn open_adjustment(
        &self,
        _: &Principal,
        _: &[u8],
        class: i16,
        _: &str,
    ) -> Result<StaffChangeId, PeerFault> {
        self.classes.lock().unwrap().push(class);
        Ok(StaffChangeId::parse(CHANGE).unwrap())
    }

    async fn post(
        &self,
        _: &Principal,
        _: &[u8],
        _: &str,
        key: &str,
    ) -> Result<MovementId, ActFault> {
        self.asked.lock().unwrap().push(key.to_owned());
        let mut lost = self.lost.lock().unwrap();
        if *lost > 0 {
            *lost -= 1;
            return Err(ActFault::Lost);
        }
        Ok(MovementId::parse("mov_01m8qedc00e008000000000001").unwrap())
    }

    fn digest(&self, bytes: &[u8]) -> [u8; 32] {
        mark(bytes)
    }

    fn adjustment_limit(&self, _: Currency) -> Option<i64> {
        Some(1_000)
    }

    fn money_step(&self, _: Currency) -> Option<i64> {
        Some(100_000)
    }

    fn adjustment_pairs(&self) -> Vec<(String, String)> {
        [("5400", "2000"), ("2000", "5400")]
            .map(|(from, to)| (from.to_owned(), to.to_owned()))
            .to_vec()
    }

    fn amount_tries(&self) -> u32 {
        2
    }

    fn change_life_seconds(&self) -> u32 {
        259_200
    }
}

impl Help for Others {
    async fn facts(&self, _: &Principal) -> Result<Vec<HelpFact>, Down> {
        if *self.down.lock().unwrap() {
            return Err(Down);
        }
        Ok(self.facts.lock().unwrap().clone())
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a part that the tests play waits for nothing"
)]
impl System for Others {
    async fn area(&self, _: &Principal, _: &'static str) -> Result<Vec<SystemValue>, Down> {
        if *self.down.lock().unwrap() {
            return Err(Down);
        }
        let mut values = self.shown.lock().unwrap().clone();
        values.push(SystemValue {
            name: Code::parse("sample").unwrap(),
            state: Code::parse("sample").unwrap(),
            job: None,
        });
        Ok(values)
    }

    async fn repeat_job(&self, _: &Principal, _: &EntityRef, key: &str) -> Result<(), ActFault> {
        self.steered(key)
    }

    async fn stop_job(&self, _: &Principal, _: &EntityRef, key: &str) -> Result<(), ActFault> {
        self.steered(key)
    }

    fn is_test(&self) -> bool {
        *self.test_cell.lock().unwrap()
    }
}

impl Others {
    fn steered(&self, key: &str) -> Result<(), ActFault> {
        self.asked.lock().unwrap().push(key.to_owned());
        let mut lost = self.lost.lock().unwrap();
        if *lost > 0 {
            *lost -= 1;
            return Err(ActFault::Lost);
        }
        Ok(())
    }
}

impl Peers for Others {
    fn settings_in_force(&self) -> bool {
        !*self.outdated.lock().unwrap()
    }

    async fn staff_decision(&self, _: &Principal, act: StaffAct<'_>) -> Result<StaffOutcome, Down> {
        self.judged.lock().unwrap().push(act.action.to_owned());
        self.risk.lock().unwrap().unwrap_or(Ok(StaffOutcome::Allow))
    }

    async fn find(&self, _: &Principal, _: Criterion<'_>) -> Result<Vec<OpsMatch>, Down> {
        if *self.down.lock().unwrap() {
            return Err(Down);
        }
        // A part that ignores the limit it was given.
        let count = *self.found.lock().unwrap();
        Ok((0..count)
            .map(|_| OpsMatch {
                party_id: PartyId::parse(PARTY).unwrap(),
                masked_name: Masked::parse("A••• M•••").unwrap(),
                masked_phone: None,
            })
            .collect())
    }

    async fn protected(&self, _: &Principal, parties: &[PartyId]) -> Result<Vec<PartyId>, Down> {
        if *self.protected_down.lock().unwrap() {
            return Err(Down);
        }
        let marked = *self.protected.lock().unwrap();
        Ok(if marked { parties.to_vec() } else { Vec::new() })
    }

    async fn unit_of(&self, _: &Principal, _: StaffId) -> Result<Option<Code>, Down> {
        Ok(self
            .unit
            .lock()
            .unwrap()
            .map(|unit| Code::parse(unit).unwrap()))
    }

    async fn queues_of(&self, _: &Principal) -> Result<Vec<QueueKind>, Down> {
        Ok(vec![QueueKind::HeldMovements, QueueKind::AmlAlerts])
    }

    async fn witnessed(&self, _: &Principal, _: u64, _: u64) -> Result<Vec<Root>, Down> {
        self.roots.lock().unwrap().clone().ok_or(Down)
    }

    async fn section(
        &self,
        _: &Principal,
        _: PartyId,
        _: OpsSection,
    ) -> Result<Vec<OpsEntry>, PeerFault> {
        if *self.down.lock().unwrap() {
            return Err(PeerFault::Down);
        }
        Ok(Vec::new())
    }

    async fn reveal(&self, _: &Principal, _: PartyId, _: &Code) -> Result<PersonalText, PeerFault> {
        if *self.down.lock().unwrap() {
            return Err(PeerFault::Down);
        }
        Ok(PersonalText::new("+251900000000".to_owned()))
    }

    fn view_lifetime_seconds(&self) -> u32 {
        900
    }

    fn view_visibility(&self) -> Visibility {
        Visibility::All
    }

    fn reveal_hourly_max(&self) -> u32 {
        2
    }

    async fn state_of(&self, _: &Principal, _: &str, _: &str) -> Result<[u8; 32], Down> {
        Ok(mark(self.state.lock().unwrap().as_bytes()))
    }

    async fn prepare_change(
        &self,
        _: &Principal,
        _: ActionCall<'_>,
    ) -> Result<StaffChangeId, PeerFault> {
        Ok(StaffChangeId::parse(CHANGE).unwrap())
    }

    async fn end_change(&self, _: &Principal, _: &str) -> Result<(), Down> {
        self.alerts.lock().unwrap().push("ended");
        Ok(())
    }

    async fn act(&self, _: &Principal, call: ActionCall<'_>) -> Result<(), ActFault> {
        let mut lost = self.lost.lock().unwrap();
        self.asked.lock().unwrap().push(call.key.to_owned());
        if *lost > 0 {
            *lost -= 1;
            return Err(ActFault::Lost);
        }
        if *self.refuse.lock().unwrap() {
            return Err(ActFault::Refused(Refused::from(GeneralError::NotAllowed)));
        }
        Ok(())
    }

    async fn queues_for(&self, _: &Principal, person: StaffId) -> Result<Vec<QueueKind>, Down> {
        // The third person works on no queue.
        Ok(if person.to_string() == THIRD {
            Vec::new()
        } else {
            vec![QueueKind::HeldMovements]
        })
    }

    fn needs_second(&self, _: &str, decision: &Code) -> bool {
        decision.as_str() == "release"
    }

    async fn decide(&self, _: &Principal, call: DecisionCall<'_>) -> Result<(), ActFault> {
        self.asked.lock().unwrap().push(call.key.to_owned());
        let mut lost = self.lost.lock().unwrap();
        if *lost > 0 {
            *lost -= 1;
            return Err(ActFault::Lost);
        }
        Ok(())
    }

    fn escalate_before_seconds(&self) -> u32 {
        900
    }

    fn queue_deadline_seconds(&self, _: QueueKind) -> u32 {
        3600
    }

    fn claim_idle_seconds(&self) -> u32 {
        // Below the bound: the module brings it inside.
        1
    }

    fn deadline_amber_percent(&self) -> u32 {
        25
    }

    fn search_max_results(&self) -> u32 {
        // Beyond the bound of the setting: the module brings it inside.
        500
    }

    fn search_daily_max(&self) -> u32 {
        20
    }

    async fn role_of(
        &self,
        _: &Principal,
        person: StaffId,
        _: &[&str],
    ) -> Result<Option<Code>, Down> {
        let person = person.to_string();
        let own = self
            .roles
            .lock()
            .unwrap()
            .iter()
            .find(|r| r.0 == person)
            .map(|r| r.1);
        let role = own
            .or(*self.role.lock().unwrap())
            .unwrap_or("fraud_analyst");
        Ok(Some(Code::parse(role).unwrap()))
    }

    fn content_mark(&self, content: &[u8]) -> [u8; 32] {
        mark(content)
    }

    async fn alert(&self, _: StaffId, code: &'static str) {
        self.alerts.lock().unwrap().push(code);
    }
}

/// A stand-in for the keyed hash: equal content, equal mark.
pub(crate) fn mark(content: &[u8]) -> [u8; 32] {
    let mut out = [0_u8; 32];
    for (lane, chunk) in out.chunks_mut(8).enumerate() {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ lane as u64;
        for byte in content {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
        chunk.copy_from_slice(&hash.to_be_bytes());
    }
    out
}

/// A key that no other request of the test run has.
fn fresh_key() -> UuidText {
    static NEXT: AtomicU64 = AtomicU64::new(16);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    UuidText::parse(&format!("00000000-0000-4000-8000-{next:012x}")).unwrap()
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) others: Arc<Others>,
    pub(crate) module: OpsModule<Others>,
    pub(crate) stop: Arc<StopAt>,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(operations::MIGRATIONS).await;
        let others = Arc::new(Others::default());
        *others.unit.lock().unwrap() = Some("north");
        let stop = Arc::new(StopAt::default());
        let module = OpsModule::new(
            Arc::clone(&others),
            Arc::new(FixedClock::new(
                Instant::from_unix_millis(1_800_000_000_000).unwrap(),
            )),
            Arc::new(SeededRandom::new(7)),
        )
        .watched_by(Boundaries::watched(stop.clone()));
        Self {
            db,
            others,
            module,
            stop,
        }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("operations", ME)
    }
}

/// A request of a member of staff who holds these permissions, under a new key.
pub(crate) fn staff<O: Declared>(person: &str, rights: &[&str]) -> Admitted<O> {
    keyed(person, rights, fresh_key())
}

/// A request that two persons stand behind.
pub(crate) fn twice<O: Declared>(person: &str, rights: &[&str]) -> Admitted<O> {
    twice_over(person, rights, [0; 32])
}

/// A request that two persons stand behind, who have signed a content with this digest.
#[allow(
    clippy::disallowed_methods,
    reason = "the test builds the evidence that the request layer would"
)]
pub(crate) fn twice_over<O: Declared>(
    person: &str,
    rights: &[&str],
    digest: [u8; 32],
) -> Admitted<O> {
    let rights = rights.iter().map(|right| Code::parse(right).unwrap());
    let signed = Signed::proven(StaffId::parse(person).unwrap(), rights)
        .with_reason(PersonalText::new("work".to_owned()))
        .proven_twice(StaffId::parse("stf_01m8qedc00e008000000000004").unwrap())
        .unwrap();
    let cell = CellId::parse("cel_01m8qedc00e008000000000001").unwrap();
    let deadline = Instant::from_unix_millis(4_000_000_000_000).unwrap();
    let asked = Call::new(over(Principal::staff(cell, signed), digest), deadline)
        .with_key(fresh_key())
        .with_features([O::OPERATION.feature]);
    Admitted::check(&asked).unwrap()
}

impl World {
    /// The digest of the journal that an adjustment keeps; of nothing for one that is not there.
    pub(crate) fn kept_digest(&self, id: &str) -> [u8; 32] {
        let asked = format!(
            "SELECT encode(preview_hash, 'hex') FROM operations.adjustment WHERE id = '{id}'"
        );
        let found = self.db.psql("postgres", &[&asked]).unwrap();
        let mut digest = [0; 32];
        for (at, byte) in digest.iter_mut().enumerate() {
            let two = found.trim().get(at * 2..at * 2 + 2);
            *byte = two.map_or(0, |two| u8::from_str_radix(two, 16).unwrap());
        }
        digest
    }
}

/// The principal with the signatures of two persons over a content with this digest, as the
/// request layer hands them on.
pub(crate) fn over(principal: Principal, digest: [u8; 32]) -> Principal {
    let signed = |mark: u8| StaffSigned {
        content: b"sample".to_vec(),
        digest,
        nonce: [mark; 32],
        credential: vec![mark],
        authenticator_data: vec![mark],
        client_data_json: vec![mark],
        signature: vec![mark],
    };
    principal.with_staff_signatures([signed(1), signed(2)])
}

#[allow(
    clippy::disallowed_methods,
    reason = "the test builds the evidence that the request layer would"
)]
pub(crate) fn keyed<O: Declared>(person: &str, rights: &[&str], key: UuidText) -> Admitted<O> {
    let rights = rights.iter().map(|right| Code::parse(right).unwrap());
    let signed = Signed::proven(StaffId::parse(person).unwrap(), rights)
        .with_reason(PersonalText::new("work".to_owned()));
    let cell = CellId::parse("cel_01m8qedc00e008000000000001").unwrap();
    let deadline = Instant::from_unix_millis(4_000_000_000_000).unwrap();
    let asked = Call::new(Principal::staff(cell, signed), deadline)
        .with_key(key)
        .with_features([O::OPERATION.feature]);
    Admitted::check(&asked).unwrap()
}

/// A call of another module, as the request layer would hand it in.
#[allow(
    clippy::disallowed_methods,
    reason = "the test builds the evidence that the request layer would"
)]
pub(crate) fn module_call<O: Declared>(module: Module) -> Admitted<O> {
    let cell = CellId::parse("cel_01m8qedc00e008000000000001").unwrap();
    let purpose = module.purposes().first().unwrap();
    let principal = Principal::module(cell, module, purpose).unwrap();
    let deadline = Instant::from_unix_millis(4_000_000_000_000).unwrap();
    let asked = Call::new(principal, deadline)
        .with_key(UuidText::parse("00000000-0000-4000-8000-000000000009").unwrap())
        .with_features([O::OPERATION.feature]);
    Admitted::check(&asked).unwrap()
}
