// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Persons who act for a company or a child: only with the right, only for that party, and
//! never with anything of another one (TRF-004).

#![allow(
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at a broken answer"
)]

use kit_contract::testing::{Ask, COMPANY};
use kit_contract::{
    ActingFor, Admitted, Body, Call, Caller, Channel, Code, Declared, EntityRef, Halted, Principal,
    UuidText, Wire, enter, leave,
};
use kit_db::{Cause, DbError};
use kit_errors::codes::parties::Parties as PartyCode;
use serde_json::{Value, json};
use transfers::*;

use crate::requests::{create, world};
use crate::world::*;

const CREATE: &str = "company.payments.create";
const VIEW: &str = "company.payments.view";
const CHILD: &str = "pty_01jv000000e00800000000000p";
const MOVEMENT: &str = "mov_01m8qedc00e008000000000001";
const RECALL: &str = "00000000-0000-4000-8000-0000000000a1";
const REQUEST: &str = "req_01m8qedc00e008000000000099";

kit_contract::module_errors! {
    /// How `party.CheckRight` refuses.
    pub enum NoRight(PartyCode) {
        /// No relation gives the right.
        Relation = NO_RIGHT_TO_ACT, PermissionDenied, No;
    }
}

/// A wish as the stand-in keeps it.
pub(crate) fn said(wish: &Wish<'_>) -> Value {
    json!({"person": wish.person, "whom": wish.whom, "relation": wish.relation,
        "rights": wish.rights, "wallet": wish.wallet,
        "amount": wish.amount.map(|m| m.write())})
}

struct Stop(Option<Halted>);

impl From<DbError> for Stop {
    fn from(_: DbError) -> Self {
        Self(None)
    }
}

/// A person of the company who holds only this right.
fn company<O: Declared>(key: u32, right: &'static str) -> Call {
    let ask = Ask::new(O::OPERATION, Caller::Business).unwrap();
    keyed(&ask.holding(right).call().unwrap(), key)
}

fn keyed(call: &Call, key: u32) -> Call {
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
    call.clone().with_key(key)
}

#[expect(
    clippy::disallowed_methods,
    reason = "the test stands for the request layer"
)]
/// Somebody who acts for the child or the adult `CHILD` with these rights.
fn acting<O: Declared>(key: u32, rights: &[&str]) -> Call {
    let base = Ask::new(O::OPERATION, Caller::Customer).unwrap();
    let base = base.call().unwrap();
    let of = base.principal();
    let session = of.evidence().session().unwrap().clone();
    let person = Principal::person(of.cell(), Channel::App, Caller::Customer, session, None);
    let rights = rights.iter().map(|right| Code::parse(right).unwrap());
    let child = ActingFor::proven(EntityRef::parse(CHILD).unwrap(), rights);
    let person = person.unwrap().on_device(of.device().unwrap());
    let call = Call::new(person.acting(child), base.deadline());
    keyed(&call.with_features([O::OPERATION.feature]), key)
}

/// A guardian who acts for a child; no table of rights speaks of children.
fn guardian<O: Declared>(key: u32) -> Call {
    acting::<O>(key, &[])
}

/// Enters an operation as the part does; the answer, or the code.
macro_rules! enters {
    ($world:expr, $call:expr, $body:expr, $op:ident, $method:ident) => {{
        async {
            let (admitted, asked) = enter::<op::$op>($call, Body::new($body))
                .map_err(|no| code::<(), Halted>(Err(no)))?;
            let admitted: Admitted<op::$op> = admitted;
            let mut context = $world.context();
            let answer = $world.module.$method(&mut context, &admitted, asked).await;
            answer
                .map(|answer| leave(&answer).into_value())
                .map_err(|no| code::<(), _>(Err(no)))
        }
        .await
    }};
}

/// The same for an operation that is handed a transaction.
macro_rules! changes {
    ($world:expr, $call:expr, $body:expr, $op:ident, $method:ident) => {{
        async {
            let (admitted, asked) = enter::<op::$op>($call, Body::new($body))
                .map_err(|no| code::<(), Halted>(Err(no)))?;
            let mut context = $world.context();
            let module = &$world.module;
            let done: Result<Value, Stop> = context
                .transaction_boxed(Cause::operation("transfer.Test"), |tx| {
                    let (admitted, asked) = (&admitted, asked.clone());
                    Box::pin(async move {
                        let done = module.$method(tx, admitted, asked).await;
                        let done = done.map_err(|no| Stop(Some(no.into())))?;
                        Ok(leave(&done).into_value())
                    })
                })
                .await;
            done.map_err(|stop| code::<(), Halted>(Err(stop.0.unwrap())))
        }
        .await
    }};
}

fn payer() -> Value {
    json!({"walletNumber": "100000000002"})
}

fn quoted(wallet: u32) -> Value {
    json!({"source": {"walletId": wallet_id(wallet)}, "receiver": payer(),
        "amount": birr(500).write(), "name": "Abeba Bekele"})
}

async fn change(world: &World, key: u32, what: &str) -> Result<Value, String> {
    let c = CREATE;
    let recall = json!({"recallId": RECALL});
    let request = json!({"requestId": REQUEST});
    match what {
        "AddPayee" => {
            let body = json!({"receiver": payer()});
            enters!(
                world,
                &company::<op::AddPayee>(key, c),
                body,
                AddPayee,
                add_payee
            )
        }
        "RemovePayee" => {
            let body = json!({"payeeId": payee_id(1)});
            let call = company::<op::RemovePayee>(key, c);
            changes!(world, &call, body, RemovePayee, remove_payee)
        }
        "CheckPayee" => {
            let body = json!({"receiver": {"payeeId": payee_id(1)}, "name": "Abeba Bekele"});
            enters!(
                world,
                &company::<op::CheckPayee>(key, c),
                body,
                CheckPayee,
                check_payee
            )
        }
        "Prepare" => {
            let call = company::<op::Prepare>(key, c);
            let mut body = quoted(7);
            body["receiver"] = json!({"payeeId": payee_id(1)});
            enters!(world, &call, body, Prepare, prepare)
        }
        "CreateRequest" => {
            let body = json!({"walletId": wallet_id(1), "payer": {"payeeId": payee_id(2)},
                "amount": birr(500).write()});
            let call = company::<op::CreateRequest>(key, c);
            changes!(world, &call, body, CreateRequest, create_request)
        }
        "AnswerRequest" => {
            let body = json!({"requestId": REQUEST, "answer": "TRANSFER_ANSWER_DECLINE"});
            let call = company::<op::AnswerRequest>(key, c);
            enters!(world, &call, body, AnswerRequest, answer_request)
        }
        "RemindRequest" => {
            let call = company::<op::RemindRequest>(key, c);
            changes!(world, &call, request, RemindRequest, remind_request)
        }
        "CancelRequest" => {
            let call = company::<op::CancelRequest>(key, c);
            changes!(world, &call, request, CancelRequest, cancel_request)
        }
        "RequestRecall" => {
            let body = json!({"movementId": MOVEMENT, "reason": "wrong_receiver"});
            let call = company::<op::RequestRecall>(key, c);
            enters!(world, &call, body, RequestRecall, request_recall)
        }
        "AnswerRecall" => {
            let body = json!({"recallId": RECALL, "accept": false});
            let call = company::<op::AnswerRecall>(key, c);
            enters!(world, &call, body, AnswerRecall, answer_recall)
        }
        "EscalateRecall" => {
            let call = company::<op::EscalateRecall>(key, c);
            changes!(world, &call, recall, EscalateRecall, escalate_recall)
        }
        other => panic!("{other}"),
    }
}

const CHANGES: [&str; 11] = [
    "AddPayee",
    "RemovePayee",
    "CheckPayee",
    "Prepare",
    "CreateRequest",
    "AnswerRequest",
    "RemindRequest",
    "CancelRequest",
    "RequestRecall",
    "AnswerRecall",
    "EscalateRecall",
];

async fn list(world: &World, key: u32, what: &str) -> Result<Value, String> {
    let body = json!({"pageSize": 10});
    match what {
        "payees" => {
            let call = company::<op::ListPayees>(key, VIEW);
            enters!(world, &call, json!({}), ListPayees, list_payees)
        }
        "requests" => {
            let call = company::<op::ListRequests>(key, VIEW);
            enters!(world, &call, body, ListRequests, list_requests)
        }
        "recalls" => {
            let call = company::<op::ListRecalls>(key, VIEW);
            enters!(world, &call, body, ListRecalls, list_recalls)
        }
        _ => {
            let call = company::<op::ListSchedules>(key, VIEW);
            enters!(world, &call, json!({}), ListSchedules, list_schedules)
        }
    }
}

const LISTS: [&str; 4] = ["payees", "requests", "recalls", "schedules"];

fn rows(world: &World) -> String {
    world.db.ask(
        "SELECT concat((SELECT count(*) FROM transfer.payee), ' ', \
         (SELECT count(*) FROM transfer.money_request), ' ', \
         (SELECT count(*) FROM transfer.prepared), ' ', \
         (SELECT count(*) FROM transfer.recall), ' ', \
         (SELECT string_agg(state, ',') FROM transfer.payee))",
    )
}

// Verifies: TRF-004 (S).
#[tokio::test(flavor = "multi_thread")]
async fn without_the_right_every_operation_for_a_company_is_refused_and_nothing_changes() {
    let world = world().await;
    let before = rows(&world);
    world.around.state().may_act = Some(false);
    for (key, what) in (1..).zip(CHANGES) {
        assert_eq!(
            change(&world, key, what).await.unwrap_err(),
            "WLT-1318",
            "{what}"
        );
    }
    for what in LISTS {
        assert_eq!(
            list(&world, 50, what).await.unwrap_err(),
            "WLT-1318",
            "{what}"
        );
    }
    let asked = world.around.state().wishes.len();
    assert_eq!(asked, CHANGES.len() + LISTS.len());
    // No answer is no yes.
    world.around.state().may_act = None;
    let silent = change(&world, 60, "AddPayee").await.unwrap_err();
    assert_eq!(silent, "WLT-0010");
    assert_eq!(rows(&world), before);
}

// Verifies: TRF-004 (S).
#[tokio::test(flavor = "multi_thread")]
async fn with_the_right_nothing_of_another_party_is_reached() {
    let world = world().await;
    let mine = create(&world, 90, asking_newcomer()).await.unwrap();
    let before = rows(&world);
    // The payees, the request and the wallet belong to the person, not to the company.
    for (key, what) in (1..).zip(CHANGES) {
        if what == "AddPayee" {
            continue;
        }
        let refused = change(&world, key, what).await.unwrap_err();
        assert_eq!(refused, "WLT-0004", "{what}");
    }
    let call = company::<op::CancelRequest>(40, CREATE);
    let body = json!({"requestId": mine});
    let refused = changes!(world, &call, body, CancelRequest, cancel_request);
    assert_eq!(refused.unwrap_err(), "WLT-0004");
    assert_eq!(rows(&world), before);
    for (what, field) in [("payees", "payees"), ("requests", "requests")] {
        let shown = list(&world, 50, what).await.unwrap();
        assert_eq!(shown[field].as_array().map_or(0, Vec::len), 0, "{what}");
    }
}

fn asking_newcomer() -> Value {
    json!({"walletId": wallet_id(1), "payer": {"payeeId": payee_id(2)},
        "amount": birr(8_000).write()})
}

// Verifies: TRF-004 (S).
#[tokio::test(flavor = "multi_thread")]
async fn what_a_company_makes_belongs_to_the_company_and_not_to_its_user() {
    let world = world().await;
    let mut own = world.around.state().wallets[0].clone();
    own.wallet_id = wallet_id(7);
    COMPANY.clone_into(&mut own.owner);
    world.around.state().wallets.push(own);
    let call = company::<op::Prepare>(1, CREATE);
    let quote = enters!(world, &call, quoted(7), Prepare, prepare).unwrap();
    assert!(quote["quote"]["quoteId"].is_string());
    let owner = "SELECT string_agg(DISTINCT party_id, ',') FROM transfer.prepared";
    assert_eq!(world.db.ask(owner), COMPANY);
    let wish = world.around.state().wishes[0].clone();
    let wanted = json!({"person": ME, "whom": COMPANY, "relation": "operate",
        "rights": [CREATE], "wallet": wallet_id(7), "amount": birr(500).write()});
    assert_eq!(wish, wanted);
    let added = change(&world, 2, "AddPayee").await.unwrap();
    let shown = list(&world, 3, "payees").await.unwrap();
    assert_eq!(shown["payees"][0]["id"], added["payee"]["id"]);
    assert_eq!(world.around.state().wishes[2]["relation"], "view");
    // The user still has the two payees of their own, and not that of the company.
    let own = admitted::<op::ListPayees>(Caller::Customer, 4);
    let mut context = world.context();
    let own = world
        .module
        .list_payees(&mut context, &own, request(json!({})));
    assert_eq!(own.await.unwrap().payees.len(), 2);
}

// Verifies: BUS-019 (S).
// Example: BUS-019/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_user_with_another_right_gets_the_code_of_the_company() {
    let world = world().await;
    let ask = Ask::new(op::Prepare::OPERATION, Caller::Business).unwrap();
    let ask = ask.holding("none").holding_also("company.invoices.create");
    let call = keyed(&ask.call().unwrap(), 1);
    let refused = enters!(world, &call, quoted(7), Prepare, prepare);
    assert_eq!(refused.unwrap_err(), "WLT-2150");
    assert_eq!(world.around.state().wishes, Vec::<Value>::new());
    assert_eq!(world.count("prepared"), 0);
}

// Verifies: TRF-004 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_guardian_acts_for_a_child_only_after_the_check_of_the_right() {
    let world = world().await;
    let body = json!({"receiver": payer()});
    world.around.state().may_act = Some(false);
    let call = guardian::<op::AddPayee>(1);
    let refused = enters!(world, &call, body.clone(), AddPayee, add_payee);
    assert_eq!(refused.unwrap_err(), "WLT-1318");
    world.around.state().may_act = Some(true);
    enters!(world, &call, body, AddPayee, add_payee).unwrap();
    let wish = world.around.state().wishes[1].clone();
    assert_eq!(
        (&wish["whom"], &wish["relation"]),
        (&json!(CHILD), &json!("operate"))
    );
    let kept =
        format!("SELECT count(*)::text FROM transfer.payee WHERE owner_party_id = '{CHILD}'");
    assert_eq!(world.db.ask(&kept), "1");
    // How a child is found and whom it blocks is not opened to a guardian.
    let call = guardian::<op::SetFindable>(2);
    let body = json!({"findableBy": "TRANSFER_FINDABLE_NOBODY"});
    let refused = changes!(world, &call, body, SetFindable, set_findable);
    assert_eq!(refused.unwrap_err(), "WLT-0004");
}

// Verifies: PTY-121, PTY-123.
#[tokio::test(flavor = "multi_thread")]
async fn a_helper_gets_an_offer_for_the_owner_and_nothing_that_lasts() {
    let world = world().await;
    world.around.state().may_act = Some(true);
    for (nth, right) in (0..).zip(["help.pay", "help.pay_named"]) {
        let call = acting::<op::Prepare>(nth, &["help.view", right]);
        let offer = enters!(world, &call, quoted(7), Prepare, prepare);
        drop(offer);
        let wish = world.around.state().wishes.last().unwrap().clone();
        let asked = (&wish["whom"], &wish["relation"]);
        assert_eq!(asked, (&json!(CHILD), &json!(right)));
    }
    // A payee, a schedule or a request would last: the question is that for a guardian, which
    // `parties` answers with no for the relation of a helper.
    let call = acting::<op::AddPayee>(3, &["help.pay"]);
    let body = json!({"receiver": payer()});
    drop(enters!(world, &call, body, AddPayee, add_payee));
    let wish = world.around.state().wishes.last().unwrap().clone();
    assert_eq!(wish["relation"], json!("operate"));
    // And without a yes of `parties` there is no offer either.
    world.around.state().may_act = Some(false);
    let call = acting::<op::Prepare>(4, &["help.pay"]);
    let refused = enters!(world, &call, quoted(7), Prepare, prepare);
    assert_eq!(refused.unwrap_err(), "WLT-1318");
}
