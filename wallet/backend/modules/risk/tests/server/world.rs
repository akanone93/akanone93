// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template, and a module on it.

use core::time::Duration;
use kit_flow::{Boundaries, StopAt};
use kit_ids::Instant;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Caller, Declared, Halt, Module, UuidText, Value, Wire};
use kit_db::{Cause, Context};
use kit_ids::{Clock, SeededRandom, SystemClock};
use kit_testdb::TestDb;
use risk::{
    Basis, Catalog, DecideResponse, Later, Observation, Person, Ports, Release, RiskApi,
    RiskConfirmation, RiskError, RiskModule, RiskOutcome, RuleVersion, ScreenAnswer, Settings,
    Signature, op,
};

/// A cause, without which the database takes no change.
pub(crate) const CAUSE: &str = "SELECT kit.open_cause('by-hand', sha256('a'), \
    'risk.ConfirmListEntry', '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";

pub(crate) const PARTY: &str = "pty_01m8qedc00e008000000000001";
pub(crate) const OTHER: &str = "pty_01m8qedc00e008000000000002";

/// The register of reported accounts: what it heard, and what staff learned of it.
#[derive(Default)]
pub(crate) struct Register {
    pub(crate) up: bool,
    pub(crate) heard: Vec<String>,
    pub(crate) late: usize,
    pub(crate) taken_back: usize,
}

/// The parts around the module, as a test sets them.
pub(crate) struct Around {
    pub(crate) settings: Mutex<Settings>,
    /// Milliseconds that the outside score takes; 0 for no connector.
    pub(crate) score_after: Mutex<u64>,
    /// What was handed to the connector; nothing where it is not active.
    pub(crate) reports: Mutex<Option<Vec<String>>>,
    pub(crate) accept: Mutex<bool>,
    pub(crate) behind: Mutex<u32>,
    pub(crate) rescreen_late: Mutex<u32>,
    pub(crate) differ: Mutex<i64>,
    pub(crate) account: Mutex<Option<String>>,
    pub(crate) version: Mutex<Option<RuleVersion>>,
    pub(crate) trials: Mutex<Vec<String>>,
    pub(crate) surged: Mutex<Vec<String>>,
    pub(crate) answer: Mutex<Option<ScreenAnswer>>,
    pub(crate) person: Mutex<Option<Person>>,
    pub(crate) entry: Mutex<Vec<String>>,
    pub(crate) parties: Mutex<Vec<String>>,
    pub(crate) restricted: Mutex<Vec<String>>,
    pub(crate) told: Mutex<Vec<String>>,
    pub(crate) profile: Mutex<Option<risk::Profile>>,
    pub(crate) alerted: Mutex<Vec<bool>>,
    pub(crate) report_due: Mutex<Vec<String>>,
    pub(crate) register: Mutex<Register>,
    pub(crate) suspect: Mutex<Vec<String>>,
    /// Who reported, and who holds the wallet at the receiver.
    pub(crate) reporter: Mutex<Option<String>>,
    pub(crate) receiver: Mutex<Option<String>>,
    /// Every call to restrict or free, in order.
    pub(crate) restrictions: Mutex<Vec<String>>,
    /// Whether the part that restricts gives no answer.
    pub(crate) mute: AtomicBool,
    /// Whether the file store takes nothing.
    pub(crate) no_files: Mutex<bool>,
    /// Whether every proof of a person is taken, for the samples.
    pub(crate) lenient: Mutex<bool>,
    /// Who leads whom; `None` where nobody knows.
    pub(crate) teams: Mutex<Option<Vec<(String, String)>>>,
}

impl Around {
    fn answers(&self) -> bool {
        !self.mute.load(Ordering::SeqCst)
    }
}

impl Ports for Around {
    fn settings(&self) -> Arc<Settings> {
        Arc::new(self.settings.lock().unwrap().clone())
    }

    fn led_by<'a>(&'a self, staff: &'a str) -> Later<'a, Option<Vec<String>>> {
        let teams = self.teams.lock().unwrap();
        let led = teams.as_ref().map(|all| {
            let own = all.iter().filter(|(leader, _)| leader == staff);
            own.map(|(_, member)| member.clone()).collect()
        });
        Box::pin(core::future::ready(led))
    }

    fn protection_evidence<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        evidence: &'a [RiskConfirmation],
    ) -> Later<'a, bool> {
        let lenient = *self.lenient.lock().unwrap();
        let good = lenient || evidence.iter().all(|e| e.evidence.as_str() == "Z29vZA==");
        Box::pin(core::future::ready(good))
    }

    fn person_answered<'a>(&'a self, _: &'a str, proof: &'a str) -> Later<'a, bool> {
        let lenient = *self.lenient.lock().unwrap();
        Box::pin(core::future::ready(lenient || proof == "cGFzcw=="))
    }

    fn account_of<'a>(&'a self, _: &'a str) -> Later<'a, Option<String>> {
        let account = self.account.lock().unwrap().clone();
        Box::pin(core::future::ready(account))
    }

    fn reports_to_connector(&self) -> bool {
        self.reports.lock().unwrap().is_some()
    }

    fn report<'a>(&'a self, body: &'a str) -> Later<'a, bool> {
        let taken = *self.accept.lock().unwrap();
        if let Some(sent) = self.reports.lock().unwrap().as_mut()
            && !taken
        {
            sent.push(body.to_owned());
        }
        Box::pin(core::future::ready(taken))
    }

    fn enter_reported<'a>(
        &'a self,
        account: &'a risk::ReportedAccount,
    ) -> Later<'a, Option<String>> {
        let mut register = self.register.lock().unwrap();
        register.heard.push(format!(
            "enter {} {} {} {}",
            account.institution, account.number, account.reason, account.reference
        ));
        Box::pin(core::future::ready(register.up.then(|| "R/1".to_owned())))
    }

    fn withdraw_reported<'a>(&'a self, account: &'a risk::ReportedAccount) -> Later<'a, bool> {
        let mut register = self.register.lock().unwrap();
        register.heard.push(format!("withdraw {}", account.number));
        Box::pin(core::future::ready(register.up))
    }

    fn fraud_register_late(&self, _: &str) {
        self.register.lock().unwrap().late += 1;
    }

    fn report_taken_back<'a>(&'a self, _: &'a str) -> Later<'a, bool> {
        self.register.lock().unwrap().taken_back += 1;
        Box::pin(core::future::ready(true))
    }

    fn fraud_report_due(&self, case: &str, _: &str) {
        self.report_due.lock().unwrap().push(case.to_owned());
    }

    fn decisions_differ(&self, decisions: &[String]) {
        self.suspect.lock().unwrap().extend_from_slice(decisions);
    }

    fn rescreen_late(&self) {
        *self.rescreen_late.lock().unwrap() += 1;
    }

    fn events_behind(&self) {
        *self.behind.lock().unwrap() += 1;
    }

    fn signals_differ(&self, count: i64) {
        *self.differ.lock().unwrap() += count;
    }

    fn catalog(&self) -> Catalog {
        catalog()
    }

    fn signed(&self, staff: &str, digest: &[u8], signature: &[u8]) -> bool {
        signature == sign(staff, digest)
    }

    fn rule_version<'a>(&'a self, _: &'a str) -> Later<'a, Option<RuleVersion>> {
        let version = self.version.lock().unwrap().clone();
        Box::pin(core::future::ready(version))
    }

    fn put_trial<'a>(&'a self, _: &'a [u8], run: &'a str, result: &'a str) -> Later<'a, bool> {
        let mut trials = self.trials.lock().unwrap();
        trials.push(format!("{run}:{result}"));
        Box::pin(core::future::ready(true))
    }

    fn reference_acts(&self) -> Vec<String> {
        let act = r#"{"kind":"payment","type":"transfer","amount":5000}"#;
        vec![act.to_owned()]
    }

    fn surge(&self, rules: &[String]) {
        self.surged.lock().unwrap().extend_from_slice(rules);
    }

    fn restrict_party<'a>(&'a self, party: &'a str) -> Later<'a, bool> {
        self.restricted.lock().unwrap().push(party.to_owned());
        Box::pin(core::future::ready(true))
    }

    fn tell_owner<'a>(&'a self, owner: &'a str, _: &'a str) -> Later<'a, bool> {
        self.told.lock().unwrap().push(owner.to_owned());
        Box::pin(core::future::ready(true))
    }

    fn profile<'a>(&'a self, _: &'a str) -> Later<'a, Option<risk::Profile>> {
        let profile = self.profile.lock().unwrap().clone();
        Box::pin(core::future::ready(profile))
    }

    fn tell_authorised<'a>(&'a self, _: &'a str, most: bool) -> Later<'a, bool> {
        self.alerted.lock().unwrap().push(most);
        Box::pin(core::future::ready(true))
    }

    fn keep_text<'a>(
        &'a self,
        _: &'a str,
        _: &'a kit_contract::PersonalText,
    ) -> Later<'a, Option<String>> {
        let kept = "nte_01m8qedc00e008000000000009".to_owned();
        Box::pin(core::future::ready(Some(kept)))
    }

    fn keep_file<'a>(&'a self, _: &'a str, _: &'a risk::RiskFilePart) -> Later<'a, Option<String>> {
        let refused = *self.no_files.lock().unwrap();
        let kept = (!refused).then(|| "doc_01m8qedc00e008000000000001".to_owned());
        Box::pin(core::future::ready(kept))
    }

    fn reported<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a risk::RiskConfirmation,
    ) -> Later<'a, Option<String>> {
        let found = self.reporter.lock().unwrap().clone();
        Box::pin(core::future::ready(found))
    }

    fn receiver_of<'a>(&'a self, _: &'a str) -> Later<'a, Option<String>> {
        let found = self.receiver.lock().unwrap().clone();
        Box::pin(core::future::ready(found))
    }

    fn restrict_amount<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        amount: i64,
        _: Instant,
    ) -> Later<'a, Option<i64>> {
        let mut made = self.restrictions.lock().unwrap();
        made.push(format!("restrict {amount}"));
        Box::pin(core::future::ready(self.answers().then_some(amount)))
    }

    fn free_amount<'a>(&'a self, _: &'a str) -> Later<'a, bool> {
        self.restrictions.lock().unwrap().push("free".to_owned());
        Box::pin(core::future::ready(self.answers()))
    }

    fn screen<'a>(&'a self, _: &'a str, _: &'a str) -> Later<'a, Option<ScreenAnswer>> {
        let answer = self.answer.lock().unwrap().clone();
        Box::pin(core::future::ready(answer))
    }

    fn person<'a>(&'a self, _: &'a str) -> Later<'a, Option<Person>> {
        let person = self.person.lock().unwrap().clone();
        Box::pin(core::future::ready(person))
    }

    fn entry_names<'a>(&'a self, _: &'a str, _: &'a str) -> Later<'a, Vec<String>> {
        let names = self.entry.lock().unwrap().clone();
        Box::pin(core::future::ready(names))
    }

    fn parties_after<'a>(&'a self, after: &'a str, _: i64) -> Later<'a, Option<Vec<String>>> {
        let parties = self.parties.lock().unwrap();
        let next = parties
            .iter()
            .filter(|p| p.as_str() > after)
            .cloned()
            .collect();
        Box::pin(core::future::ready(Some(next)))
    }

    fn score<'a>(&'a self, _: &'a str) -> Option<Later<'a, Option<u32>>> {
        let after = *self.score_after.lock().unwrap();
        (after > 0).then(|| -> Later<'a, Option<u32>> {
            Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(after)).await;
                Some(910)
            })
        })
    }
}

/// A rule of the kind `payment` in the pack `test`.
pub(crate) fn rule(id: &str, when: &str, decision: &str, priority: u32) -> String {
    format!(
        r#"{{"id":"{id}","pack":"test","runs":"before","kinds":["payment"],"when":{when},
        "outcome":{{{decision}}},"reason_code":"{id}","priority":{priority},"mode":"active",
        "valid_from":"2020-01-01T00:00:00Z"}}"#
    )
}

/// A stand-in for a signature: it binds the person to the digest.
pub(crate) fn sign(staff: &str, digest: &[u8]) -> Vec<u8> {
    [staff.as_bytes(), digest].concat()
}

/// A release of these rules that two persons signed.
pub(crate) fn signed(version: u32, rules: &[String], basis: Basis) -> Release {
    let empty = |staff: &str| Signature {
        staff: staff.to_owned(),
        bytes: Vec::new(),
    };
    let mut release = Release {
        version,
        rules: format!("[{}]", rules.join(",")),
        mandatory: "[]".to_owned(),
        author: "stf_author".to_owned(),
        signatures: [empty("stf_one"), empty("stf_two")],
        basis,
    };
    resign(&mut release);
    release
}

pub(crate) fn resign(release: &mut Release) {
    let digest = release.digest();
    for signature in &mut release.signatures {
        signature.bytes = sign(&signature.staff, &digest);
    }
}

pub(crate) fn catalog() -> Catalog {
    Catalog {
        warnings: vec!["remote_access".to_owned()],
        ..Catalog::default()
    }
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) module: RiskModule,
    pub(crate) around: Arc<Around>,
    pub(crate) stop: Arc<StopAt>,
}

impl World {
    pub(crate) async fn new(rules: &[String]) -> Self {
        Self::timed(rules, Arc::new(SystemClock)).await
    }

    /// A world whose module reads this clock.
    pub(crate) async fn timed(rules: &[String], clock: Arc<dyn Clock>) -> Self {
        let db = TestDb::new(risk::MIGRATIONS).await;
        let mut settings = Settings::new("XAF", "CM");
        settings.decision_deadline_ms = 20_000;
        let around = Arc::new(Around {
            settings: Mutex::new(settings),
            score_after: Mutex::new(0),
            reports: Mutex::new(None),
            accept: Mutex::new(false),
            behind: Mutex::new(0),
            rescreen_late: Mutex::new(0),
            differ: Mutex::new(0),
            account: Mutex::new(None),
            version: Mutex::new(None),
            trials: Mutex::new(Vec::new()),
            surged: Mutex::new(Vec::new()),
            answer: Mutex::new(None),
            person: Mutex::new(None),
            entry: Mutex::new(Vec::new()),
            parties: Mutex::new(Vec::new()),
            restricted: Mutex::new(Vec::new()),
            told: Mutex::new(Vec::new()),
            profile: Mutex::new(None),
            alerted: Mutex::new(Vec::new()),
            report_due: Mutex::new(Vec::new()),
            register: Mutex::default(),
            suspect: Mutex::new(Vec::new()),
            reporter: Mutex::new(None),
            receiver: Mutex::new(None),
            restrictions: Mutex::new(Vec::new()),
            mute: AtomicBool::new(false),
            no_files: Mutex::new(false),
            lenient: Mutex::new(false),
            teams: Mutex::new(Some(Vec::new())),
        });
        let stop = Arc::new(StopAt::default());
        let mut module = RiskModule::new(
            clock,
            Arc::new(SeededRandom::new(7)),
            around.clone(),
            &[9; 32],
        );
        module.watched_by(Boundaries::watched(stop.clone()));
        let world = Self {
            db,
            module,
            around,
            stop,
        };
        world.fed().await;
        world.release(1, rules).await;
        world
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("risk", "stf_1")
    }

    /// Changes a row behind the back of its guard, to set up what only time would bring.
    pub(crate) fn tamper(&self, statement: &str) {
        let replica = "SET LOCAL session_replication_role = replica";
        self.db
            .psql("postgres", &["BEGIN", CAUSE, replica, statement, "COMMIT"])
            .unwrap();
    }

    /// A statement of the module's own role that the database must take.
    pub(crate) fn allowed(&self, statement: &str) {
        let role = "SET LOCAL ROLE risk_write";
        let run = ["BEGIN", CAUSE, role, statement, "COMMIT"];
        self.db.psql("postgres", &run).unwrap();
    }

    /// A statement of the module's own role that the database must refuse, with this code
    /// and this text; any other failure is not a refusal.
    pub(crate) fn denied(&self, statement: &str, code: &str, text: &str) {
        let role = "SET LOCAL ROLE risk_write";
        let run = ["BEGIN", CAUSE, role, statement, "COMMIT"];
        let error = self.db.psql("postgres", &run).unwrap_err();
        assert!(
            error.contains(code) && error.contains(text),
            "{statement}: {error}"
        );
    }

    /// Puts these rules in force as a release whose silent run has passed.
    pub(crate) async fn release(&self, version: u32, rules: &[String]) {
        let release = signed(version, rules, Basis::Tried);
        self.silent_passed(&release.rules);
        let mut ctx = self.context();
        self.module.adopt(&mut ctx, release).await.unwrap();
    }

    /// Sets up a silent run of this content that has lasted its period.
    pub(crate) fn silent_passed(&self, rules: &str) {
        let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, rules.as_bytes());
        let hash = u128::from_be_bytes(digest.as_ref()[..16].try_into().unwrap());
        let low = u128::from_be_bytes(digest.as_ref()[16..].try_into().unwrap());
        let hash = format!("{hash:032x}{low:032x}");
        self.tamper(&format!(
            "INSERT INTO risk.silent_run (version_id, content_hash, rules, mandatory, ready_at)
             VALUES (gen_random_uuid(), '{hash}', '[]', '[]',
             transaction_timestamp() + interval '1 day');
             UPDATE risk.silent_run SET started_at = started_at - interval '8 days',
             ready_at = transaction_timestamp() - interval '1 minute'
             WHERE content_hash = '{hash}' AND state = 'running'"
        ));
    }

    /// The events are up to date.
    async fn fed(&self) {
        let at = kit_ids::Clock::now(&SystemClock);
        self.observe(Observation::FedUpTo(at)).await;
    }

    pub(crate) async fn observe(&self, seen: Observation<'_>) {
        let mut ctx = self.context();
        ctx.transaction_boxed(Cause::operation("risk.Observe"), |tx| {
            Box::pin(async move {
                self.module.observe(tx, seen).await.unwrap();
                Ok::<_, kit_db::DbError>(())
            })
        })
        .await
        .unwrap();
    }

    /// `risk.Decide` as this module asks it.
    pub(crate) async fn ask(
        &self,
        module: Module,
        key: u32,
        request: &Value,
    ) -> Result<DecideResponse, Halt<RiskError>> {
        let ask = Ask::new(op::Decide::OPERATION, Caller::System).unwrap();
        let call = ask.from_module(module).call().unwrap();
        let text = format!("00000000-0000-4000-8000-{key:012}");
        let call = call.with_key(UuidText::parse(&text).unwrap());
        let admitted = Admitted::<op::Decide>::check(&call).unwrap();
        let request = <op::Decide as Declared>::Request::accept(request.clone()).unwrap();
        let mut ctx = self.context();
        self.module.decide(&mut ctx, &admitted, request).await
    }

    /// The question of the module that asks this kind.
    pub(crate) async fn decide(&self, key: u32, request: &Value) -> DecideResponse {
        let text = serde_json::to_string(request).unwrap();
        if text.contains("KIND_STAFF_ACTION") {
            return self.ask(Module::Operations, key, request).await.unwrap();
        }
        let admitted = admitted::<op::Decide>(Caller::System, key, &[]);
        let request = <op::Decide as Declared>::Request::accept(request.clone()).unwrap();
        let mut ctx = self.context();
        self.module
            .decide(&mut ctx, &admitted, request)
            .await
            .unwrap()
    }

    pub(crate) async fn outcome(&self, key: u32, request: &Value) -> RiskOutcome {
        self.decide(key, request).await.decision
    }
}

/// An admitted call with its own key, with more approval than the lightest if asked for.
pub(crate) fn admitted<O: Declared>(
    caller: Caller,
    key: u32,
    approval: &[Approval],
) -> Admitted<O> {
    let mut ask = Ask::new(O::OPERATION, caller).unwrap();
    if !approval.is_empty() {
        ask = ask.showing(approval);
    }
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
    Admitted::check(&ask.call().unwrap().with_key(key)).unwrap()
}

/// The request of a payment of this many francs to this payee.
pub(crate) fn payment(movement: u32, amount: i64, payee: &str) -> Value {
    serde_json::from_str(&format!(
        r#"{{"kind":"RISK_DECISION_KIND_PAYMENT",
        "subjectId":"mov_01m8qedc00e0080000000{movement:05}","partyId":"{PARTY}",
        "quoteId":"qte_01m8qedc00e008000000000001","startedBy":"RISK_STARTED_BY_PERSON",
        "type":"transfer","payeeRef":"{payee}",
        "amount":{{"currencyCode":"XAF","minorUnits":"{amount}"}}}}"#
    ))
    .unwrap()
}
