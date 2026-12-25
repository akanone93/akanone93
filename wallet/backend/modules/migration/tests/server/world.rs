// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, the module over it, and its operations by name.

use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use aws_lc_rs::{digest, hmac};
use kit_contract::{
    Body, Call, Code, Declared, Door, Halted, Operation, PersonalText, Principal, Signed, enter,
    leave,
};
use kit_db::{Cause, Context, DbError};
use kit_ids::{CellId, Clock, MigrationRunId, StaffId, SystemClock};
use kit_ids::{FixedClock, SeededRandom};
use kit_money::{Currency, Instant, Money};
use kit_testdb::TestDb;
use migration::{
    Environments, Keys, MigrationApi, MigrationModule, OPERATIONS, Ports, Settings, op,
};
use serde_json::{Value, json};

use crate::owners::{Desks, Fake};
use crate::systems::Systems;

pub(crate) const PREPARER: &str = "stf_01jv000000e00800000000000a";
pub(crate) const APPROVER: &str = "stf_01jv000000e00800000000000b";
pub(crate) const FINANCE: &str = "stf_01jv000000e00800000000000e";
const HASH: [u8; 32] = [3; 32];

pub(crate) struct Defaults {
    pub(crate) retention: AtomicU32,
    pub(crate) end: std::sync::Mutex<Option<Instant>>,
    pub(crate) busy: std::sync::atomic::AtomicBool,
    pub(crate) switching: std::sync::atomic::AtomicBool,
    pub(crate) institution: std::sync::Mutex<Option<CellId>>,
    /// The roles of every member of staff; all of the checklist unless a test says other.
    pub(crate) roles: std::sync::Mutex<Vec<String>>,
}

pub(crate) const HOME: &str = "cel_01jv000000e00800000000000c";
const ROLES: [&str; 14] = [
    "compliance_officer",
    "finance_controller",
    "finance_operator",
    "product_manager",
    "aml_officer",
    "fraud_analyst",
    "institution_admin",
    "auditor",
    "engineer",
    "support_lead",
    "merchant_manager",
    "card_operator",
    "agent_manager",
    "marketing",
];

impl Settings for Defaults {
    fn old_code_lifetime_days(&self) -> u32 {
        730
    }
    fn file_retention_days(&self) -> u32 {
        self.retention.load(Ordering::SeqCst)
    }
    fn max_file_bytes(&self) -> u64 {
        1_000_000
    }
    fn batch(&self) -> u32 {
        2
    }
    fn batch_attempts(&self) -> u32 {
        3
    }
    fn batches_per_pass(&self) -> u32 {
        1_000
    }
    fn room(&self) -> bool {
        !self.busy.load(Ordering::SeqCst)
    }
    fn way_back_days(&self) -> u32 {
        14
    }
    fn end_notice_days(&self) -> u32 {
        60
    }
    fn old_app_end(&self) -> Option<Instant> {
        *self.end.lock().unwrap()
    }
    fn switch_open(&self) -> bool {
        self.switching.load(Ordering::SeqCst)
    }
    fn history_months(&self) -> u32 {
        13
    }
    fn institution(&self) -> Option<CellId> {
        *self.institution.lock().unwrap()
    }
    fn roles(&self, _: &str) -> Vec<String> {
        self.roles.lock().unwrap().clone()
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) module: MigrationModule,
    pub(crate) test: Arc<Fake>,
    pub(crate) copy: Arc<Fake>,
    pub(crate) live: Arc<Fake>,
    pub(crate) settings: Arc<Defaults>,
    pub(crate) clock: Arc<FixedClock>,
    /// Whether staff come without a second person.
    pub(crate) alone: std::sync::atomic::AtomicBool,
    pub(crate) desk: Arc<Desks>,
    pub(crate) systems: Arc<Systems>,
    /// Control sums of savings and points of the next runs.
    pub(crate) controls: std::sync::Mutex<Value>,
    keys: AtomicU32,
    /// Whether the next runs are update runs.
    pub(crate) update: std::sync::atomic::AtomicBool,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(migration::MIGRATIONS).await;
        let (test, copy, live) = <(Arc<Fake>, Arc<Fake>, Arc<Fake>)>::default();
        let clock = Arc::new(FixedClock::new(SystemClock.now()));
        let settings = Arc::new(Defaults {
            retention: AtomicU32::new(90),
            end: std::sync::Mutex::default(),
            busy: std::sync::atomic::AtomicBool::new(false),
            switching: std::sync::atomic::AtomicBool::new(true),
            institution: std::sync::Mutex::new(CellId::parse(HOME).ok()),
            roles: std::sync::Mutex::new(ROLES.map(str::to_owned).to_vec()),
        });
        let desk = Arc::<Desks>::default();
        let systems = Arc::<Systems>::default();
        let module = MigrationModule::new(
            clock.clone(),
            Arc::new(SeededRandom::new(7)),
            Keys::new(&HASH, &[4; 32]).unwrap(),
            settings.clone(),
            Environments {
                test: Some(test.clone()),
                live_copy: Some(copy.clone()),
                live: Some(live.clone()),
            },
            Ports {
                desk: desk.clone(),
                old: systems.clone(),
                new: systems.clone(),
                launch: systems.clone(),
            },
        );
        Self {
            db,
            module,
            test,
            copy,
            live,
            settings,
            clock,
            alone: std::sync::atomic::AtomicBool::new(false),
            desk,
            systems,
            controls: std::sync::Mutex::new(json!({})),
            keys: AtomicU32::new(1),
            update: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("migration", "stf_1")
    }

    /// One operation asked by this person of the staff, with a key of its own.
    #[expect(
        clippy::disallowed_methods,
        reason = "a test stands for the request layer and needs a third person"
    )]
    pub(crate) async fn ask(&self, by: &str, name: &str, request: Value) -> Result<Value, String> {
        let operation = Operation::find(OPERATIONS, name).unwrap();
        let granted: Vec<Code> = operation
            .of_staff()
            .map(|n| Code::parse(n).unwrap())
            .collect();
        let second = if by == APPROVER { FINANCE } else { APPROVER };
        let mut signed = Signed::proven(StaffId::parse(by).unwrap(), granted);
        if self.alone.load(Ordering::SeqCst) {
            // One person who signs twice is one signature: the evidence takes no second.
            let again = signed.clone().proven_twice(StaffId::parse(by).unwrap());
            assert!(again.is_none());
        } else {
            signed = signed
                .proven_twice(StaffId::parse(second).unwrap())
                .unwrap();
        }
        let signed = signed.with_reason(PersonalText::new("a reason".to_owned()));
        let home = CellId::parse(HOME).unwrap();
        let number = self.keys.fetch_add(1, Ordering::SeqCst);
        let key = format!("00000000-0000-4000-8000-{number:012}");
        let call = Call::new(
            Principal::staff(home, signed),
            Instant::from_unix_millis(4_102_444_800_000).unwrap(),
        )
        .with_key(kit_contract::UuidText::parse(&key).unwrap());
        match self.call(&call, name, Body::new(request)).await {
            Ok(answer) => Ok(answer.into_value()),
            Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
            Err(Halted::Unknown(unknown)) => Err(unknown.code().to_string()),
        }
    }

    pub(crate) async fn ok(&self, by: &str, name: &str, request: Value) -> Value {
        let answer = self.ask(by, name, request).await;
        answer.unwrap_or_else(|code| panic!("{name}: {code}"))
    }

    pub(crate) async fn start(
        &self,
        environment: &str,
        types: &[&str],
        totals: &[Money],
    ) -> String {
        let totals: Vec<Value> = totals
            .iter()
            .map(|m| {
                json!({"currencyCode": m.currency().code(),
                    "minorUnits": m.minor_units().to_string()})
            })
            .collect();
        let update = self.update.load(Ordering::SeqCst);
        let request = json!({"use": "first_start", "environment": environment, "update": update,
            "objectTypes": types, "controlTotals": totals});
        let mut request = request;
        for (name, value) in self.controls.lock().unwrap().as_object().unwrap() {
            request[name] = value.clone();
        }
        let answer = self.ok(PREPARER, "StartRun", request).await;
        answer["run"]["runId"].as_str().unwrap().to_owned()
    }

    pub(crate) async fn upload(
        &self,
        run: &str,
        object_type: &str,
        content: &str,
    ) -> Result<Value, String> {
        self.ask(PREPARER, "UploadFile", part(run, object_type, content))
            .await
    }

    /// A run of these files, checked. Totals are those of the old system.
    pub(crate) async fn checked(
        &self,
        environment: &str,
        files: &[(&str, &str)],
        totals: &[Money],
    ) -> String {
        let types: Vec<&str> = files.iter().map(|f| f.0).collect();
        let run = self.start(environment, &types, totals).await;
        for (object_type, content) in files {
            self.upload(&run, object_type, content).await.unwrap();
        }
        self.ok(PREPARER, "CheckRun", json!({"runId": run})).await;
        run
    }

    pub(crate) async fn approve(&self, run: &str) -> Result<Value, String> {
        let report = self
            .ok(APPROVER, "GetQualityReport", json!({"runId": run}))
            .await;
        let request = json!({"runId": run, "reportHash": report["reportHash"]});
        self.ask(APPROVER, "ApproveRun", request).await
    }

    /// A live run after both trials, approved.
    pub(crate) async fn approved(&self, files: &[(&str, &str)], totals: &[Money]) -> String {
        for environment in ["test", "live_copy"] {
            let run = self.checked(environment, files, totals).await;
            self.ok(PREPARER, "StartTrial", json!({"runId": run})).await;
        }
        let run = self.checked("live", files, totals).await;
        self.ok(PREPARER, "StartTrial", json!({"runId": run})).await;
        self.approve(&run).await.unwrap();
        run
    }

    /// A run of `test` or `live_copy` that has passed there, approved.
    pub(crate) async fn approved_in(
        &self,
        environment: &str,
        files: &[(&str, &str)],
        totals: &[Money],
    ) -> String {
        let run = self.checked(environment, files, totals).await;
        self.ok(PREPARER, "StartTrial", json!({"runId": run})).await;
        self.approve(&run).await.unwrap();
        run
    }

    /// What a test puts into the tables itself, past the rules, with a cause.
    pub(crate) fn sql(&self, statements: &str) {
        let _ = self.db.ask(&format!(
            "BEGIN; SELECT kit.open_cause('by-hand', sha256('a'), 'migration.Execute', \
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL); \
             {statements}; COMMIT"
        ));
    }

    /// A statement written as the role of the module, with a cause of its own.
    pub(crate) fn as_module(&self, statement: &str) -> Result<String, String> {
        let change = format!(
            "BEGIN; SELECT kit.open_cause('by-role', sha256('a'), 'migration.Execute', \
             '\\x00000000000000000000000000000002', sha256('b'), 'stf_1', NULL, NULL); \
             {statement}; COMMIT"
        );
        self.db
            .psql("postgres", &["SET ROLE migration_write", &change])
    }

    /// The ID of a run as the database holds it.
    pub(crate) fn row(run: &str) -> String {
        hex(&MigrationRunId::parse(run).unwrap().to_bytes())
    }

    pub(crate) async fn shown(&self, run: &str) -> Value {
        self.ok(APPROVER, "GetRun", json!({"runId": run})).await["run"].clone()
    }

    pub(crate) async fn execute(&self, run: &str) -> Result<migration::Progress, String> {
        let run = MigrationRunId::parse(run).unwrap();
        let done = self.module.execute(&mut self.context(), run).await;
        done.map_err(|refusal| format!("{refusal:?}"))
    }

    pub(crate) async fn sign(&self, by: &str, run: &str) -> Result<Value, String> {
        let hash = self.shown(run).await["totalsHash"].clone();
        let request = json!({"runId": run, "totalsHash": hash});
        self.ask(by, "SignOpeningBalances", request).await
    }

    /// The keyed hash as the module makes it, for a row that a test puts in itself.
    pub(crate) fn mark(label: &str, value: &str) -> String {
        let key = hmac::Key::new(hmac::HMAC_SHA256, &HASH);
        let mut context = hmac::Context::with_key(&key);
        for part in [label, value] {
            context.update(&(part.len() as u64).to_be_bytes());
            context.update(part.as_bytes());
        }
        hex(context.sign().as_ref())
    }
}

pub(crate) fn money(code: &str, minor: i64) -> Money {
    Money::new(Currency::parse(code).unwrap(), minor)
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut all = [0; 3];
        all[..chunk.len()].copy_from_slice(chunk);
        let bits = u32::from_be_bytes([0, all[0], all[1], all[2]]);
        for at in 0..4 {
            let sign = SIGNS[(bits >> (18 - 6 * at) & 63) as usize] as char;
            out.push(if at <= chunk.len() { sign } else { '=' });
        }
    }
    out
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in bytes {
        write!(text, "{byte:02x}").unwrap();
    }
    text
}

pub(crate) fn part(run: &str, object_type: &str, content: &str) -> Value {
    let sum = digest::digest(&digest::SHA256, content.as_bytes());
    let sum = hex(sum.as_ref());
    json!({"runId": run, "objectType": object_type, "templateVersion": 1, "part": {
        "position": 0, "content": base64(content.as_bytes()), "head": {
            "kind": "migration_file", "mediaType": "text/csv",
            "sizeBytes": content.len().to_string(), "sha256": sum}}})
}

enum Stop {
    Halted(Halted),
    Database(DbError),
}

impl From<DbError> for Stop {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

macro_rules! writes {
    ($world:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let name = <op::$op as Declared>::OPERATION.full_name;
        let answer = $world
            .context()
            .transaction_boxed(Cause::operation(name), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let answer = MigrationApi::$method(&$world.module, tx, admitted, request).await;
                    answer.map_err(|refusal| Stop::Halted(refusal.pass().into()))
                })
            })
            .await
            .map_err(|stop| match stop {
                Stop::Halted(halted) => halted,
                Stop::Database(error) => panic!("database: {error:?}"),
            })?;
        Ok(leave(&answer))
    }};
}

macro_rules! asked {
    ($world:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $world.context();
        let answer = MigrationApi::$method(&$world.module, &mut context, &admitted, request)
            .await
            .map_err(|refusal| Halted::from(refusal.pass()))?;
        Ok(leave(&answer))
    }};
}

impl Door for World {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "StartRun" => writes!(self, call, request, StartRun, start_run),
            "UploadFile" => asked!(self, call, request, UploadFile, upload_file),
            "CheckRun" => asked!(self, call, request, CheckRun, check_run),
            "StartTrial" => asked!(self, call, request, StartTrial, start_trial),
            "ApproveRun" => writes!(self, call, request, ApproveRun, approve_run),
            "ListRuns" => asked!(self, call, request, ListRuns, list_runs),
            "GetRun" => asked!(self, call, request, GetRun, get_run),
            "GetErrorFile" => asked!(self, call, request, GetErrorFile, get_error_file),
            "GetQualityReport" => {
                asked!(self, call, request, GetQualityReport, get_quality_report)
            }
            "ListMatches" => asked!(self, call, request, ListMatches, list_matches),
            "LinkParty" => writes!(self, call, request, LinkParty, link_party),
            "DecideMatch" => writes!(self, call, request, DecideMatch, decide_match),
            "SignOpeningBalances" => {
                writes!(
                    self,
                    call,
                    request,
                    SignOpeningBalances,
                    sign_opening_balances
                )
            }
            "AcceptRun" => writes!(self, call, request, AcceptRun, accept_run),
            "ResolveOldCode" => asked!(self, call, request, ResolveOldCode, resolve_old_code),
            "PauseRun" => writes!(self, call, request, PauseRun, pause_run),
            "ResumeRun" => writes!(self, call, request, ResumeRun, resume_run),
            "RollbackRun" => asked!(self, call, request, RollbackRun, rollback_run),
            "ListWaves" => asked!(self, call, request, ListWaves, list_waves),
            "GetWave" => asked!(self, call, request, GetWave, get_wave),
            "GetLaunchList" => asked!(self, call, request, GetLaunchList, get_launch_list),
            "SignLaunchPoint" => {
                writes!(self, call, request, SignLaunchPoint, sign_launch_point)
            }
            "StartSwitch" => asked!(self, call, request, StartSwitch, start_switch),
            "GoBack" => asked!(self, call, request, GoBack, go_back),
            "PlanWave" => writes!(self, call, request, PlanWave, plan_wave),
            "AdvanceWave" => writes!(self, call, request, AdvanceWave, advance_wave),
            "ResumeRollout" => writes!(self, call, request, ResumeRollout, resume_rollout),
            "StopRollout" => writes!(self, call, request, StopRollout, stop_rollout),
            "StartFullExport" => {
                asked!(self, call, request, StartFullExport, start_full_export)
            }
            "ConfirmDeletion" => asked!(self, call, request, ConfirmDeletion, confirm_deletion),
            other => panic!("no operation {other}"),
        }
    }
}
