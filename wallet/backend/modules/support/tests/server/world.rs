// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template, with the module over it and
//! stand-ins for the other parts.

use core::future::{Future, ready};
use core::time::Duration;
use std::sync::{Arc, Mutex, MutexGuard};

use aws_lc_rs::aead::{AES_256_GCM, Aad, RandomizedNonceKey};
use kit_contract::shared::queue::QueueItem;
use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Code, Declared, Language, Refusal, Token, UuidText, enter};
use kit_db::Context;
use kit_ids::{
    ConversationId, FixedClock, Instant, MovementId, PartyId, SeededRandom, ServiceNoticeId,
    StaffId,
};
use kit_money::Currency;
use kit_money::Money;
use kit_testdb::TestDb;
use support::{
    About, Adjustment, AdjustmentAnswer, Alert, AnswerDocument, Article, AssistantAnswer,
    AssistantQuestion, Calendar, CallbackWanted, Confidence, Deadline, DeskMessage, Finding, Keys,
    Ports, SecretWords, Settings, StaffView, SupportError, SupportModule, SupportNotice, Team,
    Verdict,
};

pub(crate) const PERSON: &str = "pty_01jv000000e00800000000000a";
pub(crate) const OTHER: &str = "pty_01jv000000e00800000000000g";
pub(crate) const T: &str = "2026-12-01T09:15:04.120Z";

struct Reading;

impl kit_class::Purpose for Reading {
    fn name(&self) -> &'static str {
        "support.SendMessage"
    }
}

/// What the scanner finds: nothing in a clean file.
#[derive(Clone, Copy)]
pub(crate) struct Verdicts(pub(crate) Option<Finding>);

/// An answer of the assistant.
#[derive(Clone)]
pub(crate) struct Said {
    pub(crate) text: String,
    pub(crate) source: String,
    pub(crate) confidence: Confidence,
}

/// What the other parts answer in a test.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a switch of one stand-in"
)]
pub(crate) struct State {
    pub(crate) settings: Settings,
    pub(crate) conflicted: Option<bool>,
    pub(crate) words: Option<SecretWords>,
    pub(crate) at_institution: Option<bool>,
    pub(crate) assistant: Option<Said>,
    /// Sources of the last question.
    pub(crate) asked: Vec<String>,
    /// The question and the history as they left.
    pub(crate) sent: Vec<String>,
    pub(crate) callbacks: Vec<String>,
    pub(crate) languages: Vec<&'static str>,
    /// Whether `configuration` answers about planned work.
    pub(crate) planned: bool,
    /// Who was told that a fault is over.
    pub(crate) over: Vec<PartyId>,
    pub(crate) view: StaffView,
    /// Nothing while the scanner does not answer.
    pub(crate) scan: Option<Verdicts>,
    pub(crate) wrong_hash: bool,
    pub(crate) told: Vec<Finding>,
    pub(crate) alerts: Vec<Alert>,
    pub(crate) desk_up: bool,
    /// What the desk has taken: position, text, whether with a file.
    pub(crate) desk: Vec<(i32, String, bool)>,
    pub(crate) closed: Vec<String>,
    /// Who a new complaint is about.
    pub(crate) about: Option<About>,
    /// Whether the queue and the release of documents take work.
    pub(crate) cases_up: bool,
    /// Queue items: ID, priority, reason.
    pub(crate) queued: Vec<(String, &'static str, String)>,
    pub(crate) withdrawn: Vec<String>,
    /// Released answers: outcome, words, authority.
    pub(crate) released: Vec<(String, String, String)>,
    /// What the owner of the money says; nothing while it does not answer.
    pub(crate) adjustment: Option<AdjustmentAnswer>,
    /// The most that a role may sign; nothing where it is not known.
    pub(crate) role_limit: Option<i64>,
    /// What it was asked: amount in minor units and who asked.
    pub(crate) adjustments: Vec<(i64, StaffId)>,
    /// Whether a hold keeps records; nothing while `consent` does not answer.
    pub(crate) hold: Option<bool>,
    /// The queue items as they were handed over.
    pub(crate) items: Vec<QueueItem>,
    /// What the other parts know of disputes.
    pub(crate) dispute: crate::disputes::Parts,
}

/// A moment shortly before now as the database counts it.
fn recently(db: &TestDb) -> Instant {
    let ms = db.ask("SELECT floor(extract(epoch FROM now() - interval '1 day') * 1000)::bigint");
    Instant::from_unix_millis(ms.trim().parse().unwrap()).unwrap()
}

pub(crate) struct Stub(Mutex<State>);

impl Stub {
    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }
}

pub(crate) fn code(text: &str) -> Code {
    Code::parse(text).unwrap()
}

fn team(name: &str) -> Team {
    let day = Some((8 * 60, 17 * 60));
    Team {
        code: code(name),
        week: [day, day, day, day, day, None, None],
        utc_offset: 0,
        holidays: Vec::new(),
    }
}

fn hours(n: u64) -> Duration {
    Duration::from_secs(n * 3600)
}

fn settings() -> Settings {
    Settings {
        external_desk: false,
        teams: vec![team("general"), team("cards"), team("payments")],
        assistant: false,
        assistant_timeout: Duration::from_secs(10),
        call_number: Some(Token::parse("8199").unwrap()),
        call_code_lifetime: Duration::from_mins(5),
        confirm_lifetime: Duration::from_mins(2),
        outgoing_call_lifetime: Duration::from_mins(15),
        open_conversations: 3,
        conversation_idle: hours(72),
        conversation_reopen: hours(72),
        file_max_bytes: 10 << 20,
        voice_max: Duration::from_mins(2),
        files_per_case: 10,
        scan_timeout: Duration::from_mins(5),
        desk_delay_alert: Duration::from_mins(15),
        claim_idle: Duration::from_mins(30),
        offline_articles: 10,
        wait_sample: 50,
        calendar: Some(Calendar {
            utc_offset: 0,
            weekend: vec![6, 7],
            holidays: Vec::new(),
            closes: 17 * 60,
        }),
        complaint_deadlines: ["fees", "service"]
            .map(|c| Deadline {
                category: code(c),
                days: 10,
                business_days: true,
            })
            .to_vec(),
        root_causes: vec![code("tariff"), code("network")],
        authority: Some("The ombudsman".to_owned()),
        notice_before: hours(48),
        customer_reply_time: hours(120),
        reopen_window: hours(30 * 24),
        reopen_days: None,
        compensation_max: None,
        case_rate: 5,
        disputes: crate::disputes::dispute_settings(),
    }
}

fn english() -> SecretWords {
    let list = |words: &str| words.split(' ').map(str::to_owned).collect();
    SecretWords {
        secret: list("pin password passcode otp cvv cvc code"),
        asking: list("send tell give share enter type confirm provide need what reply"),
        digits: list("zero oh one two three four five six seven eight nine"),
    }
}

pub(crate) fn article(
    name: &str,
    title: &str,
    body: &str,
    rank: Option<u32>,
    public: bool,
) -> Article {
    Article {
        code: code(name),
        version: 1,
        language: Language::parse("en").unwrap(),
        title: title.to_owned(),
        body: body.to_owned(),
        audio: None::<Token>,
        links: vec![code("WLT-1001")],
        public,
        audience: vec![Caller::Customer],
        offline_rank: rank,
    }
}

impl Ports for Stub {
    fn settings(&self) -> impl Future<Output = Option<Settings>> + Send {
        ready(Some(self.state().settings.clone()))
    }
    fn secret_words(
        &self,
        language: &Language,
    ) -> impl Future<Output = Option<SecretWords>> + Send {
        let words = self.state().words.clone();
        ready(words.filter(|_| language.as_str() == "en"))
    }
    fn assistant_at_institution(&self) -> impl Future<Output = Option<bool>> + Send {
        ready(self.state().at_institution)
    }
    fn assistant_answer(
        &self,
        question: AssistantQuestion<'_>,
    ) -> impl Future<Output = Option<AssistantAnswer>> + Send {
        let mut state = self.state();
        state.asked = question
            .sources
            .iter()
            .map(|s| s.code.to_string())
            .collect();
        state.sent = vec![question.question.to_owned()];
        let history = question.history.iter().map(|(_, text)| text.clone());
        state.sent.extend(history);
        let said = state.assistant.clone();
        ready(said.map(|s| AssistantAnswer::Answered {
            text: s.text,
            used_sources: vec![s.source],
            confidence: s.confidence,
        }))
    }
    fn queue_callback(&self, callback: CallbackWanted) -> impl Future<Output = Option<()>> + Send {
        self.state().callbacks.push(callback.request.to_string());
        ready(Some(()))
    }
    fn languages(&self) -> impl Future<Output = Option<Vec<Language>>> + Send {
        let all = self.state().languages.clone();
        ready(all.iter().map(|l| Language::parse(l).ok()).collect())
    }
    fn planned_work(
        &self,
        _: &Language,
    ) -> impl Future<Output = Option<Vec<SupportNotice>>> + Send {
        ready(self.state().planned.then(Vec::new))
    }
    fn notice_over(
        &self,
        party: PartyId,
        _: ServiceNoticeId,
        _: &[Code],
    ) -> impl Future<Output = Option<()>> + Send {
        self.state().over.push(party);
        ready(Some(()))
    }
    fn articles(&self, _: &Language) -> impl Future<Output = Option<Vec<Article>>> + Send {
        ready(Some(vec![
            article(
                "transfer_limits",
                "Transfer limits",
                "Limits depend on the level.",
                Some(1),
                true,
            ),
            article(
                "agent_float",
                "Agent float",
                "For signed in people.",
                None,
                false,
            ),
        ]))
    }
    fn owns_movement(
        &self,
        _: &str,
        movement: MovementId,
    ) -> impl Future<Output = Option<bool>> + Send {
        ready(Some(movement.to_string().ends_with('1')))
    }
    fn owns_card(&self, _: &str, _: &str) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    fn staff_view(&self, _: StaffId) -> impl Future<Output = Option<StaffView>> + Send {
        ready(Some(self.state().view.clone()))
    }
    fn conflicted(&self, _: StaffId, _: PartyId) -> impl Future<Output = Option<bool>> + Send {
        ready(self.state().conflicted)
    }
    fn pseudonym(&self, _: PartyId) -> impl Future<Output = Option<String>> + Send {
        ready(Some("pseudonym".to_owned()))
    }
    fn scan(
        &self,
        _: &str,
        _: &str,
        content: &[u8],
    ) -> impl Future<Output = Option<Verdict>> + Send {
        let state = self.state();
        let mut sha256 = [0_u8; 32];
        sha256.copy_from_slice(
            aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, content).as_ref(),
        );
        if state.wrong_hash {
            sha256 = [9; 32];
        }
        ready(state.scan.map(|v| Verdict {
            finding: v.0,
            sha256,
        }))
    }
    fn file_rejected(
        &self,
        _: PartyId,
        _: &str,
        finding: Finding,
    ) -> impl Future<Output = Option<()>> + Send {
        self.state().told.push(finding);
        ready(Some(()))
    }
    fn alert(&self, alert: Alert) -> impl Future<Output = Option<()>> + Send {
        self.state().alerts.push(alert);
        ready(Some(()))
    }
    fn create_ticket(&self, m: DeskMessage<'_>) -> impl Future<Output = Option<String>> + Send {
        let mut state = self.state();
        let up = state.desk_up;
        if up {
            state
                .desk
                .push((m.position, m.text.to_owned(), m.file.is_some()));
        }
        ready(up.then(|| format!("ticket-{}", m.conversation)))
    }
    fn add_message(&self, _: &str, m: DeskMessage<'_>) -> impl Future<Output = Option<()>> + Send {
        let mut state = self.state();
        let up = state.desk_up;
        if up {
            state
                .desk
                .push((m.position, m.text.to_owned(), m.file.is_some()));
        }
        ready(up.then_some(()))
    }
    fn complained_about(
        &self,
        _: PartyId,
        _: Option<MovementId>,
        _: &Code,
    ) -> impl Future<Output = Option<About>> + Send {
        ready(self.state().about.clone())
    }
    fn customer_confirmed(
        &self,
        _: &UuidText,
        party: PartyId,
        _: PartyId,
    ) -> impl Future<Output = Option<bool>> + Send {
        ready(Some(party.to_string() == PERSON))
    }
    fn queue_case(&self, item: QueueItem) -> impl Future<Output = Option<()>> + Send {
        let mut state = self.state();
        let up = state.cases_up;
        if up {
            let entry = (
                item.id.as_str().to_owned(),
                item.priority.code(),
                item.reason_code.as_str().to_owned(),
            );
            state.queued.push(entry);
            state.items.push(item);
        }
        ready(up.then_some(()))
    }
    fn withdraw_case(&self, item: Code) -> impl Future<Output = Option<()>> + Send {
        let mut state = self.state();
        let up = state.cases_up;
        if up {
            state.withdrawn.push(item.as_str().to_owned());
        }
        ready(up.then_some(()))
    }
    fn release_answer(
        &self,
        document: AnswerDocument,
    ) -> impl Future<Output = Option<Token>> + Send {
        let mut state = self.state();
        let up = state.cases_up;
        if up {
            let words = document.text.text().reveal_for(&Reading).to_owned();
            state
                .released
                .push((document.outcome, words, document.authority));
        }
        ready(up.then(|| Token::parse("doc-1").unwrap()))
    }
    fn role_limit(&self, _: StaffId, ability: &str) -> impl Future<Output = Option<Money>> + Send {
        // Compensation is paid in the money of the settings, a credit in that of the dispute.
        let currency = if ability == "compensate" {
            "USD"
        } else {
            "XAF"
        };
        let currency = Currency::parse(currency).unwrap();
        let limit = self.state().role_limit;
        ready(limit.map(|minor| Money::new(currency, minor)))
    }
    fn adjustment(
        &self,
        adjustment: Adjustment,
    ) -> impl Future<Output = Option<AdjustmentAnswer>> + Send {
        let mut state = self.state();
        let asked = (adjustment.amount.minor_units(), adjustment.asked_by);
        state.adjustments.push(asked);
        ready(state.adjustment)
    }
    fn under_hold(&self, _: PartyId) -> impl Future<Output = Option<bool>> + Send {
        ready(self.state().hold)
    }
    fn close_ticket(&self, ticket: &str) -> impl Future<Output = Option<()>> + Send {
        let mut state = self.state();
        let up = state.desk_up;
        if up {
            state.closed.push(ticket.to_owned());
        }
        ready(up.then_some(()))
    }
}

/// The UUID of an entity ID or of a row, as SQL takes it.
pub(crate) fn uuid_of(bytes: [u8; 16]) -> String {
    format!("{:032x}", u128::from_be_bytes(bytes))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|b| [b >> 4, b & 0xf])
        .filter_map(|half| char::from_digit(u32::from(half), 16))
        .collect()
}

pub(crate) fn party(id: &str) -> String {
    uuid_of(PartyId::parse(id).unwrap().to_bytes())
}

/// The sample ID of a conversation.
pub(crate) fn cnv(n: char) -> String {
    format!("cnv_01m8qedc00e00800000000000{n}")
}

pub(crate) fn cnv_uuid(id: &str) -> String {
    uuid_of(ConversationId::parse(id).unwrap().to_bytes())
}

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) stub: Arc<Stub>,
    pub(crate) module: SupportModule<Stub>,
    pub(crate) watch: Arc<crate::stops::Watching>,
}

pub(crate) type Result<T> = core::result::Result<T, Refusal<SupportError>>;

/// Runs one operation that writes in its own transaction, as the request layer does.
macro_rules! write {
    ($world:expr, $op:ident, $method:ident, $ask:expr, $key:expr, $request:expr) => {{
        let admitted = $crate::world::admit::<support::op::$op>($ask, $key);
        let request: <support::op::$op as kit_contract::Declared>::Request = $request;
        let api = &$world.module;
        let mut context = $world.context();
        context
            .transaction_boxed(kit_db::Cause::operation("support.Test"), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    support::SupportApi::$method(api, tx, admitted, request)
                        .await
                        .map_err($crate::world::Stop::from)
                })
            })
            .await
            .map_err($crate::world::Stop::refusal)
    }};
}
pub(crate) use write;

pub(crate) enum Stop {
    Refused(Refusal<SupportError>),
    Database(kit_db::DbError),
}

impl From<kit_db::DbError> for Stop {
    fn from(error: kit_db::DbError) -> Self {
        Self::Database(error)
    }
}

impl From<Refusal<SupportError>> for Stop {
    fn from(refusal: Refusal<SupportError>) -> Self {
        Self::Refused(refusal)
    }
}

impl Stop {
    pub(crate) fn refusal(self) -> Refusal<SupportError> {
        match self {
            Self::Refused(refusal) => refusal,
            Self::Database(error) => panic!("database: {error:?}"),
        }
    }
}

/// A person or a member of staff with the key of this number.
pub(crate) fn admit<O: Declared>(ask: (Caller, bool), key: u8) -> Admitted<O> {
    let (caller, another) = ask;
    let named = Ask::new(O::OPERATION, caller);
    let mut ask = named.unwrap_or_else(|| Ask::stranger(O::OPERATION, caller));
    if another {
        ask = ask.another();
    }
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-0000000000{key:02}")).unwrap();
    Admitted::check(&ask.call().unwrap().with_key(key)).unwrap()
}

/// The request from its JSON form.
pub(crate) fn request<O: Declared>(json: &serde_json::Value) -> O::Request {
    let body = kit_contract::Body::new(json.clone());
    let call = Ask::new(O::OPERATION, O::OPERATION.access.first().unwrap().caller)
        .unwrap()
        .call()
        .unwrap();
    enter::<O>(&call, body).unwrap().1
}

pub(crate) const CUSTOMER: (Caller, bool) = (Caller::Customer, false);
pub(crate) const STRANGER: (Caller, bool) = (Caller::Customer, true);
pub(crate) const CLERK: (Caller, bool) = (Caller::Staff, false);
pub(crate) const CLERK_TWO: (Caller, bool) = (Caller::Staff, true);

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(support::MIGRATIONS).await;
        let stub = Arc::new(Stub(Mutex::new(State {
            settings: settings(),
            conflicted: Some(false),
            words: Some(english()),
            at_institution: Some(true),
            assistant: None,
            asked: Vec::new(),
            sent: Vec::new(),
            callbacks: Vec::new(),
            languages: vec!["en"],
            planned: true,
            over: Vec::new(),
            view: StaffView {
                teams: vec![code("general")],
                views: Vec::new(),
            },
            scan: None,
            wrong_hash: false,
            told: Vec::new(),
            alerts: Vec::new(),
            desk_up: true,
            desk: Vec::new(),
            closed: Vec::new(),
            about: None,
            cases_up: true,
            queued: Vec::new(),
            withdrawn: Vec::new(),
            released: Vec::new(),
            adjustment: None,
            role_limit: Some(1_000_000_000),
            adjustments: Vec::new(),
            hold: Some(false),
            items: Vec::new(),
            dispute: crate::disputes::Parts::new(recently(&db)),
        })));
        let now = Instant::parse(T).unwrap();
        let mut module = SupportModule::new(
            stub.clone(),
            Keys::new(&[1; 32], &[2; 32]).unwrap(),
            Arc::new(FixedClock::new(now)),
            Arc::new(SeededRandom::new(7)),
            db.open("support", kit_testdb::LIMITS),
        );
        let watch = crate::stops::Watching::attach(&mut module);
        Self {
            db,
            stub,
            module,
            watch,
        }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("support", "stf_1")
    }

    /// A change by the administrator, past every trigger: for situations of a test.
    pub(crate) fn set(&self, table: &str, statement: &str) {
        let _ = self.db.ask(&format!(
            "ALTER TABLE support.{table} DISABLE TRIGGER USER;
             {statement};
             ALTER TABLE support.{table} ENABLE TRIGGER USER;"
        ));
    }

    /// A conversation with a sample ID: waiting for staff, with one message of the customer.
    pub(crate) fn conversation(&self, n: char, owner: &str) {
        let id = cnv_uuid(&cnv(n));
        self.set(
            "conversation",
            &format!(
                "INSERT INTO support.conversation (id, owner, party_id, state, channel, language,
                     team, context, last_seq, created_at, waiting_since, etag, cause_id)
                 VALUES ('{id}', '{owner}', '{}', 'waiting_staff', 'app', 'en', 'general', '{{}}',
                     1, '{T}', '{T}', 1, gen_random_uuid())",
                party(owner)
            ),
        );
        let row = [n as u8; 16];
        let mut body = b"My payment is missing".to_vec();
        let key = RandomizedNonceKey::new(&AES_256_GCM, &[2; 32]).unwrap();
        let nonce = key
            .seal_in_place_append_tag(Aad::from(row), &mut body)
            .unwrap();
        let mut stored = nonce.as_ref().to_vec();
        stored.append(&mut body);
        self.set(
            "message",
            &format!(
                "INSERT INTO support.message (conversation_id, seq, id, author, body, created_at,
                     cause_id)
                 VALUES ('{id}', 1, '{}', 'customer', '\\x{}', '{T}', gen_random_uuid())",
                uuid_of(row),
                hex(&stored)
            ),
        );
    }

    /// Runs a statement as the module does and returns why it was refused.
    pub(crate) fn refusal(&self, statement: &str) -> String {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'support.Test', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE support_write";
        self.db
            .psql("support", &["BEGIN", cause, role, statement, "COMMIT"])
            .expect_err(statement)
    }
}
