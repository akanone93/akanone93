// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Requests and splits: paid once, by the person asked, with the amount asked, and not a way
//! to reach or find people.

#![allow(
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at a broken answer"
)]

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Halted, UuidText, Wire};
use kit_ids::{MovementId, QuoteId};
use serde_json::{Value, json};
use transfers::*;

use crate::world::*;

/// A call of me, or of the other person.
pub(crate) fn by<O: Declared>(other: bool, key: u32) -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, Caller::Customer).unwrap();
    let ask = if other { ask.another() } else { ask };
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
    Admitted::check(&ask.call().unwrap().with_key(key)).unwrap()
}

/// An operation that is handed a transaction: the body of its answer, or the code.
macro_rules! in_tx {
    ($world:expr, $method:ident, $op:ident, $other:expr, $key:expr, $body:expr) => {{
        let mut context = $world.context();
        let admitted = by::<op::$op>($other, $key);
        let module = &$world.module;
        let body: Value = $body;
        let answer = std::sync::Mutex::new(Err(String::new()));
        let done: Result<(), Stop> = context
            .transaction_boxed(kit_db::Cause::operation("transfer.Test"), |tx| {
                let (admitted, body, answer) = (&admitted, body.clone(), &answer);
                Box::pin(async move {
                    match module.$method(tx, admitted, request(body)).await {
                        Ok(done) => {
                            *answer.lock().unwrap() = Ok(done.write());
                            Ok(())
                        }
                        Err(refusal) => {
                            *answer.lock().unwrap() = Err(code::<(), _>(Err(refusal)));
                            Err(Stop)
                        }
                    }
                })
            })
            .await;
        drop(done);
        answer.into_inner().unwrap()
    }};
}
pub(crate) use in_tx;

/// Payee 1 is Bob, payee 2 the other person.
pub(crate) async fn world() -> World {
    let world = World::new().await;
    world.payee(1, ME, 2, true);
    world.payee(2, ME, 6, true);
    world
}

pub(crate) fn asking(payee: u32, amount: i64) -> Value {
    json!({"walletId": wallet_id(1), "payer": {"payeeId": payee_id(payee)},
        "amount": birr(amount).write()})
}

pub(crate) async fn create(world: &World, key: u32, body: Value) -> Result<String, String> {
    let answer = in_tx!(world, create_request, CreateRequest, false, key, body);
    answer.map(|a| a["request"]["id"].as_str().unwrap().to_owned())
}

pub(crate) async fn answer(
    world: &World,
    key: u32,
    id: &str,
    what: &str,
) -> Result<AnswerRequestResponse, String> {
    let mut context = world.context();
    let admitted = by::<op::AnswerRequest>(true, key);
    let body = json!({"requestId": id, "answer": format!("TRANSFER_ANSWER_{what}"),
        "source": {"walletId": wallet_id(6)}});
    let done = world
        .module
        .answer_request(&mut context, &admitted, request(body))
        .await;
    done.map_err(|halt| code::<(), Halted>(Err(halt.into())))
}

fn state(world: &World) -> String {
    world.db.ask(
        "SELECT coalesce(string_agg(state, ',' ORDER BY created_at), '') \
         FROM transfer.money_request",
    )
}

/// Changes a row as no code of the module can: to let time pass.
pub(crate) fn later(world: &World, statement: &str) {
    world.owner(&format!(
        "SET LOCAL session_replication_role = replica; {statement}"
    ));
}

pub(crate) async fn moved(world: &World, quote: QuoteId, number: u32, what: &str) {
    let movement = MovementId::parse(&format!("mov_01m8qedc00e00800000000{number:04}")).unwrap();
    let mut context = world.context();
    let module = &world.module;
    match what {
        "created" => module.movement_created(&mut context, quote, movement).await,
        "failed" => module.movement_failed(&mut context, quote, movement).await,
        _ => {
            module
                .movement_completed(&mut context, quote, movement)
                .await
        }
    }
    .unwrap();
}

// Verifies: TRF-061, TRF-062.
// Example: TRF-062/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_is_paid_once_by_the_person_asked() {
    let world = world().await;
    let id = create(&world, 1, asking(2, 8_000)).await.unwrap();
    assert_eq!(create(&world, 1, asking(2, 8_000)).await.unwrap(), id);
    assert_eq!(world.count("money_request"), 1);
    // The requester is not the payer.
    let mut context = world.context();
    let mine = by::<op::AnswerRequest>(false, 2);
    let body = json!({"requestId": id, "answer": "TRANSFER_ANSWER_DECLINE"});
    let done = world
        .module
        .answer_request(&mut context, &mine, request(body))
        .await;
    assert_eq!(code(done), "WLT-0004");

    // Two phones at once: one quote.
    let (one, two) = tokio::join!(answer(&world, 3, &id, "PAY"), answer(&world, 4, &id, "PAY"));
    let (won, lost, key) = match (one, two) {
        (Ok(won), Err(lost)) => (won, lost, 3),
        (Err(lost), Ok(won)) => (won, lost, 4),
        (one, two) => panic!("{:?} {:?}", one.err(), two.err()),
    };
    assert_eq!(lost, "WLT-1831");
    assert_eq!(world.count("request_quote"), 1);
    assert!(won.request.unknown_requester);
    let quote = won.quote.unwrap();
    assert_eq!(quote.amount, birr(8_000));
    let again = answer(&world, key, &id, "PAY").await.unwrap();
    assert_eq!(again.quote.unwrap().quote_id, quote.quote_id);
    // While it is prepared nobody declines or cancels it.
    assert_eq!(
        answer(&world, 5, &id, "DECLINE").await.err().unwrap(),
        "WLT-1831"
    );
    let cancelled = in_tx!(
        world,
        cancel_request,
        CancelRequest,
        false,
        6,
        json!({"requestId": id})
    );
    assert_eq!(cancelled.unwrap_err(), "WLT-1831");

    moved(&world, quote.quote_id, 1, "created").await;
    later(
        &world,
        "UPDATE transfer.money_request SET live_quote_expires_at = now() - interval '1 s'",
    );
    assert_eq!(
        answer(&world, 7, &id, "PAY").await.err().unwrap(),
        "WLT-1831"
    );
    moved(&world, quote.quote_id, 1, "completed").await;
    moved(&world, quote.quote_id, 1, "completed").await;
    assert_eq!(state(&world), "paid");
    assert_eq!(
        answer(&world, 8, &id, "PAY").await.err().unwrap(),
        "WLT-1830"
    );
}

// Verifies: TRF-062.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_payment_frees_the_request_and_an_expired_one_is_closed() {
    let world = world().await;
    let id = create(&world, 1, asking(2, 8_000)).await.unwrap();
    let first = answer(&world, 2, &id, "PAY").await.unwrap().quote.unwrap();
    moved(&world, first.quote_id, 1, "failed").await;
    let second = answer(&world, 3, &id, "PAY").await.unwrap().quote.unwrap();
    assert_ne!(first.quote_id, second.quote_id);
    later(
        &world,
        "UPDATE transfer.money_request SET live_quote_expires_at = now() - interval '1 s', \
         expires_at = now() - interval '1 s'",
    );
    assert_eq!(
        answer(&world, 4, &id, "PAY").await.err().unwrap(),
        "WLT-1830"
    );
    let mut context = world.context();
    world
        .module
        .expire_requests(&mut context, 10)
        .await
        .unwrap();
    assert_eq!(state(&world), "expired");
}

// Verifies: TRF-064, TRF-065, TRF-076.
#[tokio::test(flavor = "multi_thread")]
async fn requests_cannot_flood_a_person_and_their_notes_are_bounded() {
    let world = world().await;
    let noted = |text: String| {
        let mut body = asking(2, 100);
        body["note"] = json!(text);
        body
    };
    assert_eq!(
        create(&world, 1, noted("é".repeat(141))).await.unwrap_err(),
        "WLT-1842"
    );
    assert_ne!(
        create(&world, 2, noted("pay\u{202e}here".to_owned()))
            .await
            .unwrap_err(),
        ""
    );
    // A typed value is no payer: it would be a look-up without a count.
    let mut body = asking(2, 100);
    body["payer"] = json!({"phone": "+251911000001"});
    assert_ne!(create(&world, 3, body).await.unwrap_err(), "");
    assert_eq!(world.count("money_request"), 0);

    let id = create(&world, 4, noted("é".repeat(140))).await.unwrap();
    create(&world, 5, asking(2, 100)).await.unwrap();
    assert_eq!(
        create(&world, 6, asking(2, 100)).await.unwrap_err(),
        "WLT-1832"
    );
    create(&world, 7, asking(1, 100)).await.unwrap();
    create(&world, 8, asking(1, 100)).await.unwrap();
    assert_eq!(
        create(&world, 9, asking(1, 100)).await.unwrap_err(),
        "WLT-1832"
    );

    let body = json!({ "requestId": id });
    in_tx!(
        world,
        remind_request,
        RemindRequest,
        false,
        10,
        body.clone()
    )
    .unwrap();
    let again = in_tx!(
        world,
        remind_request,
        RemindRequest,
        false,
        11,
        body.clone()
    );
    assert_eq!(again.unwrap_err(), "WLT-1833");
    let theirs = in_tx!(world, remind_request, RemindRequest, true, 12, body);
    assert_eq!(theirs.unwrap_err(), "WLT-0004");
    let dump = world
        .db
        .ask("SELECT string_agg(o::text, ' ') FROM transfer.kit_outbox o");
    assert!(!dump.contains("éé"));
}

// Verifies: TRF-061, TRF-071.
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_requester_reaches_nobody() {
    let world = world().await;
    let id = create(&world, 1, asking(2, 100)).await.unwrap();
    let done = answer(&world, 2, &id, "DECLINE_AND_BLOCK").await.unwrap();
    assert_eq!(done.request.state, TransferRequestState::Declined);
    answer(&world, 3, &id, "DECLINE").await.unwrap();
    assert_eq!(
        create(&world, 4, asking(2, 100)).await.unwrap_err(),
        "WLT-1800"
    );
    assert_eq!(world.count("money_request"), 1);
    assert_ne!(
        world.as_module(&format!(
            "INSERT INTO transfer.money_request (id, requester_party_id, requester_wallet_id, \
         origin, payer_party_id, currency, expires_at) VALUES \
         ('req_01m8qedc00e008000000000001', '{ME}', '{}', 'customer', '{NEWCOMER}', 'ETB', \
         now() + interval '1 day')",
            wallet_id(1)
        )),
        ""
    );
}

// Verifies: TRF-060, TRF-062.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_holds_what_a_request_is_paid_with() {
    let world = world().await;
    let id = create(&world, 1, asking(2, 8_000)).await.unwrap();
    let quote = answer(&world, 2, &id, "PAY")
        .await
        .unwrap()
        .quote
        .unwrap()
        .quote_id;
    let attempts = [
        "UPDATE transfer.money_request SET state = 'paid', movement_id = \
         'mov_01m8qedc00e008000000000001'",
        "UPDATE transfer.money_request SET state = 'cancelled'",
        "UPDATE transfer.money_request SET amount = 1",
        "UPDATE transfer.money_request SET payer_party_id = requester_party_id",
        "UPDATE transfer.money_request SET expires_at = expires_at + interval '1 day'",
        "UPDATE transfer.money_request SET live_quote_id = 'qte_01m8qedc00e008000000000009'",
        "UPDATE transfer.money_request SET reminders_sent = 3",
        "DELETE FROM transfer.money_request",
        "DELETE FROM transfer.request_quote",
    ];
    for statement in attempts {
        assert_ne!(world.as_module(statement), "", "{statement}");
    }
    // A quote of another payment is not taken for a request of another amount.
    let other = create(&world, 3, asking(2, 9_000)).await.unwrap();
    let taken =
        format!("SELECT 1 / (transfer.hold_request('{other}', '{quote}', now()) <> 'held')::int");
    assert_eq!(world.as_module(&taken), "");
    let forced = format!(
        "INSERT INTO transfer.request_quote (quote_id, request_id) VALUES ('{quote}', '{other}')"
    );
    assert_ne!(world.as_module(&forced), "");
}

// Verifies: TRF-067, TRF-068.
// Example: TRF-067/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_split_adds_up_and_asks_only_people_the_owner_knows() {
    let world = world().await;
    let split = |mode: &str, shares: Value| {
        json!({"total": birr(10_000).write(), "mode": format!("TRANSFER_SPLIT_MODE_{mode}"),
            "shares": shares})
    };
    let share = |party: &str| json!({ "partyId": party });
    let three = json!([share(ME), share(NEWCOMER), share(BOB)]);
    let wrong = [
        split("EQUAL", json!([share(NEWCOMER)])),
        split("EQUAL", json!([share(NEWCOMER), share(NEWCOMER)])),
        split(
            "INDIVIDUAL",
            json!([
            {"partyId": ME, "amount": birr(5_000).write()},
            {"partyId": NEWCOMER, "amount": birr(4_999).write()}]),
        ),
        split("EQUAL", json!([share(ME), share(HIDDEN)])),
        {
            let mut body = split("EQUAL", three.clone());
            body["sourceMovementId"] = json!("mov_01m8qedc00e008000000000007");
            body
        },
    ];
    for (key, body) in (1_u32..).zip(wrong) {
        let done = in_tx!(world, create_split, CreateSplit, false, key, body.clone());
        assert!(done.is_err(), "{body}");
    }
    assert_eq!((world.count("split"), world.count("money_request")), (0, 0));

    let body = split("EQUAL", three);
    let made = in_tx!(world, create_split, CreateSplit, false, 9, body.clone()).unwrap();
    let parts: Vec<String> = made["split"]["shares"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            format!(
                "{} {}",
                s["amount"]["minorUnits"],
                s["state"].as_str().unwrap()
            )
        })
        .collect();
    let again = in_tx!(world, create_split, CreateSplit, false, 9, body).unwrap();
    assert_eq!(made, again);
    assert_eq!(world.count("money_request"), 2);
    assert_eq!(parts.len(), 3, "{parts:?}");
    assert!(
        parts[0].contains("3334") && parts[0].ends_with("own"),
        "{parts:?}"
    );
    assert!(
        parts[1].contains("3333") && parts[2].ends_with("open"),
        "{parts:?}"
    );
    // No share is added or changed afterwards.
    let more = format!(
        "INSERT INTO transfer.split_share (split_id, position, party_id, amount) \
         SELECT id, 4, '{HIDDEN}', 1 FROM transfer.split"
    );
    assert_ne!(world.as_module(&more), "");
    assert_ne!(world.as_module("UPDATE transfer.split SET total = 1"), "");

    let id = made["split"]["id"].as_str().unwrap();
    let close = json!({ "splitId": id });
    let theirs = in_tx!(world, close_split, CloseSplit, true, 10, close.clone());
    assert_eq!(theirs.unwrap_err(), "WLT-0004");
    in_tx!(world, close_split, CloseSplit, false, 11, close).unwrap();
    assert_eq!(state(&world), "cancelled,cancelled");
}

// Verifies: TRF-060.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_is_paid_only_with_its_code_and_by_somebody_else() {
    let world = world().await;
    let body = json!({"walletId": wallet_id(6), "amount": birr(8_000).write()});
    let made = in_tx!(world, create_request, CreateRequest, true, 1, body.clone()).unwrap();
    let again = in_tx!(world, create_request, CreateRequest, true, 1, body).unwrap();
    assert_eq!(made, again);
    let (id, secret) = (
        made["request"]["id"].as_str().unwrap(),
        made["linkCode"].as_str().unwrap(),
    );
    let pay = |other: bool, key: u32, link: Option<&str>| {
        let mut body = json!({"requestId": id, "answer": "TRANSFER_ANSWER_PAY",
            "source": {"walletId": wallet_id(1)}});
        if let Some(link) = link {
            body["linkCode"] = json!(link);
        }
        let admitted = by::<op::AnswerRequest>(other, key);
        let world = &world;
        async move {
            let mut context = world.context();
            let done = world
                .module
                .answer_request(&mut context, &admitted, request(body))
                .await;
            done.map(|d| d.quote.unwrap())
                .map_err(|halt| code::<(), _>(Err(halt)))
        }
    };
    assert_eq!(pay(false, 2, None).await.unwrap_err(), "WLT-0004");
    let wrong = "0".repeat(64);
    assert_eq!(pay(false, 3, Some(&wrong)).await.unwrap_err(), "WLT-0004");
    assert_eq!(pay(true, 4, Some(secret)).await.unwrap_err(), "WLT-0004");
    let quote = pay(false, 5, Some(secret)).await.unwrap();
    assert_eq!(quote.amount, birr(8_000));
    assert_eq!(pay(false, 6, Some(secret)).await.unwrap_err(), "WLT-1831");
    moved(&world, quote.quote_id, 1, "completed").await;
    assert_eq!(state(&world), "paid");
}

// Verifies: TRF-066.
#[tokio::test(flavor = "multi_thread")]
async fn the_network_makes_one_request_for_each_reference() {
    let world = world().await;
    let asked = NetworkRequest {
        reference: "net-1".to_owned(),
        payer_phone: phone(0),
        account: BankAccount {
            bank_code: "BANKA".to_owned(),
            number: "100200305".to_owned(),
        },
        amount: birr(500),
        note: None,
    };
    let mut context = world.context();
    for _ in 0..2 {
        world
            .module
            .network_request(&mut context, &asked)
            .await
            .unwrap();
    }
    assert_eq!(world.count("money_request"), 1);
    let id = world.db.ask("SELECT id FROM transfer.money_request");
    // Another account of the vault is never paid.
    let stored = world.around.state().accounts.clone();
    for account in world.around.state().accounts.values_mut() {
        account.number = "100200301".to_owned();
    }
    let mut pay = async |key| {
        let body = json!({"requestId": id, "answer": "TRANSFER_ANSWER_PAY",
            "source": {"walletId": wallet_id(1)}});
        let admitted = by::<op::AnswerRequest>(false, key);
        let module = &world.module;
        module
            .answer_request(&mut context, &admitted, request(body))
            .await
    };
    world.instant(2, true).await;
    assert_ne!(code(pay(3).await), "");
    assert_eq!(world.count("prepared"), 0);
    world.around.state().accounts = stored;
    let quote = pay(4).await.unwrap().quote.unwrap();
    assert_eq!(quote.movement_type.as_str(), "instant_out");
    let again = pay(4).await.unwrap().quote.unwrap();
    assert_eq!(again.quote_id, quote.quote_id);
    // One payment in preparation.
    assert_eq!(code(pay(5).await), "WLT-1831");
    assert_eq!(world.count("request_quote"), 1);
    for statement in [
        "UPDATE transfer.network_account SET value_hash = sha256('x')",
        "DELETE FROM transfer.network_account",
        "UPDATE transfer.money_request SET network_request_ref = 'net-2'",
    ] {
        assert_ne!(world.as_module(statement), "", "{statement}");
    }
}
