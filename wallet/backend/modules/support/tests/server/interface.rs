// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The built operations pass the checks of their interface on a real database.

use core::future::Future;
use std::sync::Mutex;

use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Declared, Door, Halted, Operation, enter, leave};
use kit_db::Cause;
use kit_errors::Code;
use kit_ids::{ComplaintId, ServiceNoticeId};
use serde_json::{Value, json};
use support::{Finding, OPERATIONS, SupportApi, SupportError, op};

use crate::world::{
    CLERK, OTHER, PERSON, Stop, T, Verdicts, World, admit, cnv, cnv_uuid, hex, party, uuid_of,
};

const BUILT: [&str; 53] = [
    "RegisterClaim",
    "DecideClaim",
    "CloseReceiverClaim",
    "ReleaseFile",
    "BookProvisionalCredit",
    "Compensate",
    "GetDisputeEvidence",
    "ClaimComplaint",
    "AskComplaintQuestion",
    "NameConcernedStaff",
    "ReleaseCallCheck",
    "ReopenComplaint",
    "ListOwnCases",
    "OpenComplaint",
    "OpenComplaintFor",
    "RegisterComplaint",
    "WithdrawComplaint",
    "AnswerQuestion",
    "GetComplaint",
    "AnswerComplaint",
    "Escalate",
    "RecordRootCause",
    "ListCases",
    "GetServiceState",
    "WatchNotice",
    "GetMeasures",
    "MarkQuality",
    "PublishNotice",
    "EndNotice",
    "StartCall",
    "RequestCallback",
    "GetCallState",
    "AnswerCallConfirmation",
    "VerifyCaller",
    "CheckCallCode",
    "AskCallConfirmation",
    "SearchHelp",
    "GetArticle",
    "RateArticle",
    "StartConversation",
    "SendMessage",
    "UploadFile",
    "SolveConversation",
    "ListConversations",
    "GetConversation",
    "ReplyConversation",
    "HandOver",
    "GetDispute",
    "OpenDispute",
    "WithdrawDispute",
    "AnswerDispute",
    "AppealDispute",
    "DecideDispute",
];

struct Real {
    world: World,
    before: usize,
    given: String,
    /// The operations for which the first complaint was already put into its state.
    ready: Mutex<Vec<String>>,
}

fn counted(world: &World) -> usize {
    let count = world.db.ask(
        "SELECT (SELECT count(*) FROM support.request)
            + (SELECT count(*) FROM support.message)
            + (SELECT count(*) FROM support.part)
            + (SELECT count(*) FROM support.callback)
            + (SELECT count(*) FROM support.notice_watch)
            + (SELECT count(*) FROM support.notice_text)
            + (SELECT count(*) FROM support.quality)
            + (SELECT count(*) FROM support.article_feedback)
            + (SELECT count(*) FROM support.complaint)
            + (SELECT count(*) FROM support.case_step)
            + (SELECT count(*) FROM support.case_statement)
            + (SELECT count(*) FROM support.case_outbox)
            + (SELECT count(*) FROM support.ability_record)",
    );
    count.trim().parse().unwrap()
}

macro_rules! acts {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.world.context();
        let answer = SupportApi::$method(&$door.world.module, &mut context, &admitted, request)
            .await
            .map_err(Halted::from)?;
        Ok(leave(&answer))
    }};
}

macro_rules! reads {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.world.context();
        let answer = SupportApi::$method(&$door.world.module, &mut context, &admitted, request)
            .await
            .map_err(|refusal| Halted::from(refusal.pass()))?;
        Ok(leave(&answer))
    }};
}

macro_rules! writes {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let name = <op::$op as Declared>::OPERATION.full_name;
        let api = &$door.world.module;
        let mut context = $door.world.context();
        let answer = context
            .transaction_boxed(Cause::operation(name), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    SupportApi::$method(api, tx, admitted, request)
                        .await
                        .map_err(Stop::from)
                })
            })
            .await
            .map_err(|stop| Halted::from(stop.refusal().pass()))?;
        Ok(leave(&answer))
    }};
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        self.complaint_for(operation);
        match operation {
            "OpenComplaint" => writes!(self, call, request, OpenComplaint, open_complaint),
            "OpenComplaintFor" => {
                writes!(self, call, request, OpenComplaintFor, open_complaint_for)
            }
            "RegisterClaim" => writes!(self, call, request, RegisterClaim, register_claim),
            "DecideClaim" => writes!(self, call, request, DecideClaim, decide_claim),
            "RegisterComplaint" => {
                writes!(self, call, request, RegisterComplaint, register_complaint)
            }
            "WithdrawComplaint" => {
                writes!(self, call, request, WithdrawComplaint, withdraw_complaint)
            }
            "AnswerQuestion" => writes!(self, call, request, AnswerQuestion, answer_question),
            "GetComplaint" => reads!(self, call, request, GetComplaint, get_complaint),
            "AnswerComplaint" => writes!(self, call, request, AnswerComplaint, answer_complaint),
            "Escalate" => writes!(self, call, request, Escalate, escalate),
            "RecordRootCause" => {
                writes!(self, call, request, RecordRootCause, record_root_cause)
            }
            "ListCases" => reads!(self, call, request, ListCases, list_cases),
            "ReopenComplaint" => {
                writes!(self, call, request, ReopenComplaint, reopen_complaint)
            }
            "ListOwnCases" => reads!(self, call, request, ListOwnCases, list_own_cases),
            "GetDispute" => reads!(self, call, request, GetDispute, get_dispute),
            "AnswerDispute" => writes!(self, call, request, AnswerDispute, answer_dispute),
            "AppealDispute" => writes!(self, call, request, AppealDispute, appeal_dispute),
            "DecideDispute" => writes!(self, call, request, DecideDispute, decide_dispute),
            "OpenDispute" => writes!(self, call, request, OpenDispute, open_dispute),
            "WithdrawDispute" => {
                writes!(self, call, request, WithdrawDispute, withdraw_dispute)
            }
            "SearchHelp" => reads!(self, call, request, SearchHelp, search_help),
            "GetArticle" => reads!(self, call, request, GetArticle, get_article),
            "RateArticle" => writes!(self, call, request, RateArticle, rate_article),
            "StartConversation" => {
                writes!(self, call, request, StartConversation, start_conversation)
            }
            "SendMessage" => writes!(self, call, request, SendMessage, send_message),
            "UploadFile" => writes!(self, call, request, UploadFile, upload_file),
            "SolveConversation" => {
                writes!(self, call, request, SolveConversation, solve_conversation)
            }
            "ListConversations" => {
                reads!(self, call, request, ListConversations, list_conversations)
            }
            "GetConversation" => {
                reads!(self, call, request, GetConversation, get_conversation)
            }
            "ReplyConversation" => {
                writes!(self, call, request, ReplyConversation, reply_conversation)
            }
            "HandOver" => writes!(self, call, request, HandOver, hand_over),
            "StartCall" => writes!(self, call, request, StartCall, start_call),
            "RequestCallback" => {
                writes!(self, call, request, RequestCallback, request_callback)
            }
            "GetCallState" => reads!(self, call, request, GetCallState, get_call_state),
            "AnswerCallConfirmation" => writes!(
                self,
                call,
                request,
                AnswerCallConfirmation,
                answer_call_confirmation
            ),
            "VerifyCaller" => writes!(self, call, request, VerifyCaller, verify_caller),
            "CheckCallCode" => {
                let (admitted, request) = enter::<op::CheckCallCode>(call, request)?;
                let mut context = self.world.context();
                let api = &self.world.module;
                let answer = SupportApi::check_call_code(api, &mut context, &admitted, request)
                    .await
                    .map_err(Halted::from)?;
                Ok(leave(&answer))
            }
            "AskCallConfirmation" => writes!(
                self,
                call,
                request,
                AskCallConfirmation,
                ask_call_confirmation
            ),
            "GetServiceState" => {
                reads!(self, call, request, GetServiceState, get_service_state)
            }
            "WatchNotice" => writes!(self, call, request, WatchNotice, watch_notice),
            "GetMeasures" => reads!(self, call, request, GetMeasures, get_measures),
            "MarkQuality" => writes!(self, call, request, MarkQuality, mark_quality),
            "ReleaseCallCheck" => {
                writes!(self, call, request, ReleaseCallCheck, release_call_check)
            }
            "PublishNotice" => writes!(self, call, request, PublishNotice, publish_notice),
            "EndNotice" => writes!(self, call, request, EndNotice, end_notice),
            other => self.ability(other, call, request).await,
        }
    }
}

impl Real {
    /// The operations that the abilities of staff added.
    async fn ability(&self, operation: &str, call: &Call, request: Body) -> Result<Body, Halted> {
        match operation {
            "CloseReceiverClaim" => {
                writes!(
                    self,
                    call,
                    request,
                    CloseReceiverClaim,
                    close_receiver_claim
                )
            }
            "GetDisputeEvidence" => reads!(
                self,
                call,
                request,
                GetDisputeEvidence,
                get_dispute_evidence
            ),
            "ReleaseFile" => reads!(self, call, request, ReleaseFile, release_file),
            "ClaimComplaint" => writes!(self, call, request, ClaimComplaint, claim_complaint),
            "AskComplaintQuestion" => writes!(
                self,
                call,
                request,
                AskComplaintQuestion,
                ask_complaint_question
            ),
            "NameConcernedStaff" => writes!(
                self,
                call,
                request,
                NameConcernedStaff,
                name_concerned_staff
            ),
            "BookProvisionalCredit" => acts!(
                self,
                call,
                request,
                BookProvisionalCredit,
                book_provisional_credit
            ),
            "Compensate" => acts!(self, call, request, Compensate, compensate),
            other => panic!("no operation {other}"),
        }
    }
}

/// Every situation has a database of its own. They are made ahead beside the test, because one
/// after the other they take most of its time.
struct Stage {
    ready: tokio::sync::Mutex<tokio::sync::mpsc::Receiver<World>>,
    _makers: kit_jobs::Tasks,
}

impl Stage {
    fn new() -> Self {
        let mut makers = kit_jobs::Tasks::new();
        let (ahead, ready) = tokio::sync::mpsc::channel(3);
        for _ in 0..3 {
            let ahead = ahead.clone();
            makers.start(async move { while ahead.send(World::new().await).await.is_ok() {} });
        }
        Self {
            ready: tokio::sync::Mutex::new(ready),
            _makers: makers,
        }
    }
}

impl Bench for Stage {
    type Door = Real;

    async fn stage(&self, given: &str) -> Real {
        let world = self.ready.lock().await.recv().await.unwrap();
        world.conversation('1', PERSON);
        world.conversation('2', OTHER);
        // The first conversation was answered after 600 s: the median of its team.
        world.set(
            "conversation",
            &format!(
                "UPDATE support.conversation SET first_answered_at = created_at + interval '600 s'
                 WHERE id = '{}'",
                cnv_uuid(&cnv('1'))
            ),
        );
        complaints(&world, given);
        crate::disputes::stage(&world, given);
        world.stub.state().settings.disputes.tricked.receiver_share = 50;
        world.arrived(5000);
        calls(&world, given);
        notice(&world, '1');
        match given {
            "a second request" => notice(&world, '3'),
            "a language is missing" => world.stub.state().languages = vec!["en", "am"],
            "a member of staff is blocked" => world.set(
                "code_block",
                "INSERT INTO support.code_block (staff, cause_id)
                 VALUES ('stf_01jv000000e00800000000000h', gen_random_uuid())",
            ),
            "the conversation is solved" => world.set(
                "conversation",
                &format!(
                    "UPDATE support.conversation SET state = 'solved', solved_at = now(),
                         etag = 1 WHERE id = '{}'",
                    cnv_uuid(&cnv('1'))
                ),
            ),
            _ => {}
        }
        match given {
            "outside the opening hours" => world.stub.state().settings.teams[0].week = [None; 7],
            "a second request" => world.conversation('3', PERSON),
            "the limit of open conversations is reached" => {
                world.conversation('3', PERSON);
                world.conversation('4', PERSON);
            }
            "the type is not allowed" => world.stub.state().settings.file_max_bytes = 3,
            "the scanner rejected the file" => {
                world.stub.state().scan = Some(Verdicts(Some(Finding::Infected)));
                world.set(
                    "attachment",
                    &format!(
                        "INSERT INTO support.attachment (id, conversation_id, upload_key, scan,
                             cause_id)
                         VALUES (gen_random_uuid(), '{}', '00000000-0000-4000-8000-000000000001',
                             'rejected', gen_random_uuid())",
                        cnv_uuid(&cnv('1'))
                    ),
                );
            }
            _ => {}
        }
        if given == "a checked file" {
            world
                .photo_as("00000000-0000-4000-8000-000000000001", "clean")
                .await;
        }
        let before = counted(&world);
        Real {
            world,
            before,
            given: given.to_owned(),
            ready: Mutex::new(Vec::new()),
        }
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        core::future::ready(counted(&door.world) - door.before)
    }
}

impl Real {
    /// The samples name one complaint for operations that need it in different states.
    fn complaint_for(&self, operation: &str) {
        let mut ready = self.ready.lock().unwrap();
        if ready.iter().any(|o| o == operation) {
            return;
        }
        ready.push(operation.to_owned());
        crate::disputes::before(&self.world, operation, &self.given);
        let state = match operation {
            "OpenComplaint" | "RegisterComplaint" | "OpenComplaintFor"
                if self.given != "a complaint about this is open" =>
            {
                "state = 'closed', outcome = 'withdrawn', root_cause = 'withdrawn',
                 closed_at = now()"
            }
            "AnswerQuestion" => "state = 'waiting_customer', waiting_since = now()",
            "AskComplaintQuestion" => {
                "state = 'checking', assignee = 'stf_01jv000000e00800000000000b'"
            }
            "Compensate" => {
                let limit = kit_money::Currency::parse("USD").unwrap();
                let limit = kit_money::Money::new(limit, 500);
                self.world.stub.state().settings.compensation_max = Some(limit);
                "state = 'answered', outcome = 'upheld', reason_code = 'x', root_cause = 'tariff',
                 answered_at = now(), reopen_window = interval '30 days'"
            }
            "CloseReceiverClaim" => {
                self.world.set(
                    "receiver_claim",
                    "INSERT INTO support.receiver_claim (movement_id, original_id, party_id,
                         currency, amount, opened_at, cause_id)
                     SELECT movement_id, '01a22ee6-b000-7000-8000-000000000002', party_id, 'XAF',
                         2500, '2026-12-01T09:15:04Z', gen_random_uuid()
                     FROM support.dispute LIMIT 1",
                );
                return;
            }
            "DecideClaim" => {
                self.world.set(
                    "incoming_claim",
                    "INSERT INTO support.incoming_claim (id, number, claimant, reference,
                         movement_id, party_id, currency, received, claimed, share,
                         registered_by, opened_at, due_at, cause_id)
                     SELECT '00000000-0000-4000-8000-000000000001', 'K7F3Q9M2XE1', 'BANKXTXT',
                         'case-1', movement_id, party_id, 'XAF', 5000, 5000, 50, 'stf_x',
                         '2026-12-01T09:15:04Z', '2026-12-15T17:00:00Z', gen_random_uuid()
                     FROM support.dispute LIMIT 1",
                );
                return;
            }
            "ReopenComplaint" if self.given == "the window has passed" => {
                "state = 'answered', outcome = 'upheld', reason_code = 'x', root_cause = 'tariff',
                 answered_at = now() - interval '31 days', reopen_window = interval '30 days'"
            }
            "ReopenComplaint" => {
                "state = 'answered', outcome = 'upheld', reason_code = 'x', root_cause = 'tariff',
                 answered_at = now(), reopen_window = interval '30 days'"
            }
            "ListCases" => {
                // Staff see every open case; the sample shows one.
                let id = complaint_uuid('2');
                self.world.set(
                    "complaint",
                    &format!(
                        "UPDATE support.complaint SET state = 'closed', outcome = 'withdrawn',
                             root_cause = 'withdrawn', closed_at = now() WHERE id = '{id}'"
                    ),
                );
                return;
            }
            _ => return,
        };
        let id = complaint_uuid('1');
        self.world.set(
            "complaint",
            &format!("UPDATE support.complaint SET {state} WHERE id = '{id}'"),
        );
    }
}

fn complaint_uuid(n: char) -> String {
    let id = format!("cmp_01m8qedc00e00800000000000{n}");
    uuid_of(ComplaintId::parse(&id).unwrap().to_bytes())
}

/// The complaints with sample IDs: one of the customer, one of somebody else and, for a second
/// request, another of the customer.
fn complaints(world: &World, given: &str) {
    let mut seeded = vec![
        ('1', PERSON, "K7F3Q9M2XAD", "fees"),
        ('2', OTHER, "K7F3Q9M2XBF", "fees"),
    ];
    if given == "a second request" {
        seeded.push(('3', PERSON, "K7F3Q9M2XC1", "cards"));
    }
    let staff = admit::<op::Escalate>(CLERK, 1);
    let staff = staff.principal().staff_id().unwrap().to_string();
    let excluded = (given == "the person or team is complained about").then_some(staff);
    let about = excluded.map_or_else(|| "NULL".to_owned(), |s| format!("'{s}'"));
    for (n, owner, number, category) in seeded {
        world.set(
            "complaint",
            &format!(
                "INSERT INTO support.complaint (id, number, owner, party_id, source, category,
                     description, state, received_at, due_at, unit, days, team, step_by,
                     about_staff, cause_id)
                 VALUES ('{}', '{number}', '{owner}', '{}', 'app', '{category}', '\\x00',
                     'received', '{T}', '2026-12-15T17:00:00Z', 'business_days', 10, 'general',
                     '{owner}', {about}, gen_random_uuid())",
                complaint_uuid(n),
                party(owner)
            ),
        );
    }
    if given == "the root cause is missing" {
        world.stub.state().settings.root_causes.clear();
    }
}

/// A published fault with a sample ID.
fn notice(world: &World, n: char) {
    let id = format!("ntc_01m8qedc00e00800000000000{n}");
    let id = uuid_of(ServiceNoticeId::parse(&id).unwrap().to_bytes());
    world.set(
        "service_notice",
        &format!(
            "INSERT INTO support.service_notice
                 (id, services, channels, from_at, expected_until, cause_id)
             VALUES ('{id}', 'transfers', 'app', '{T}', '2026-12-15T17:00:00Z',
                 gen_random_uuid())"
        ),
    );
    world.set(
        "notice_text",
        &format!(
            "INSERT INTO support.notice_text (notice_id, language, body, cause_id)
             VALUES ('{id}', 'en', 'Transfers are slow', gen_random_uuid())"
        ),
    );
}

/// The calls that the samples name.
fn calls(world: &World, given: &str) {
    let staff = admit::<op::AskCallConfirmation>(CLERK, 1);
    let staff = staff.principal().staff_id().unwrap().to_string();
    let key = aws_lc_rs::hmac::Key::new(aws_lc_rs::hmac::HMAC_SHA256, &[1; 32]);
    // An open call with a chosen ID, and what was asked in it under another one.
    let open = |n: char, owner: &str, asked: Option<(char, &str)>| {
        let row = format!("00000000-0000-4000-8000-00000000000{n}");
        let (state, id, until) = asked.map_or(("none", "NULL".to_owned(), "NULL"), |(c, until)| {
            let id = format!("'00000000-0000-4000-8000-00000000000{c}'");
            ("asked", id, until)
        });
        world.set(
            "call",
            &format!(
                "INSERT INTO support.call (id, party_id, direction, topic, cause_id, staff_id,
                     open_until, confirmation, confirmation_id, confirm_until)
                 VALUES ('{row}', '{}', 'out', 'cards', gen_random_uuid(), '{staff}',
                     now() + interval '10 min', '{state}', {id}, {until})",
                party(owner)
            ),
        );
    };
    match given {
        "the time to answer has passed" => {
            open('3', PERSON, Some(('1', "now() - interval '1 s'")));
        }
        "the code is wrong" => {}
        _ => {
            let soon = "now() + interval '2 min'";
            open('1', PERSON, None);
            open('2', OTHER, None);
            open('3', PERSON, Some(('1', soon)));
            open('4', OTHER, Some(('2', soon)));
            for code in ["483920", "110022"] {
                let text = format!("call-code:{code}");
                let hash = hex(aws_lc_rs::hmac::sign(&key, text.as_bytes()).as_ref());
                world.set(
                    "call",
                    &format!(
                        "INSERT INTO support.call (id, party_id, direction, topic, code_hash,
                             code_until, cause_id)
                         VALUES (gen_random_uuid(), '{}', 'in', 'cards', '\\x{hash}',
                             now() + interval '5 min', gen_random_uuid())",
                        party(PERSON)
                    ),
                );
            }
        }
    }
}

/// The table and the samples of the built operations; the codes that only others give.
#[tokio::test(flavor = "multi_thread")]
async fn the_built_operations_pass_the_suite() {
    let table: Vec<Operation> = OPERATIONS
        .iter()
        .filter(|o| BUILT.contains(&o.name))
        .copied()
        .collect();
    let mut cases: Value = serde_json::from_str(support::CASES).unwrap();
    let rows = cases.as_array_mut().unwrap();
    rows.retain(|c| BUILT.contains(&c["operation"].as_str().unwrap()));
    let cases = json!(rows).to_string();
    let shown: Vec<&str> = [
        "WLT-2301", "WLT-2302", "WLT-2303", "WLT-2304", "WLT-2305", "WLT-2306", "WLT-2307",
        "WLT-2330", "WLT-2310", "WLT-2311", "WLT-2312", "WLT-2313", "WLT-2320", "WLT-2321",
        "WLT-2322", "WLT-2323", "WLT-2324",
    ]
    .to_vec();
    let elsewhere: Vec<Code> = <SupportError as kit_contract::ContractError>::documented()
        .iter()
        .filter(|c| !shown.contains(&c.to_string().as_str()))
        .copied()
        .collect();
    let stage = Stage::new();
    let table = Box::leak(table.into_boxed_slice());
    let run = kit_contract::suite::run::<_, SupportError>(&stage, table, &cases, &elsewhere);
    let found = Box::pin(run).await;
    assert_eq!(found, Vec::<String>::new());
}
