// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Programs that pay for a person (PMT-100 to PMT-106): what the person allows and decides,
//! one payment for each order also when it arrives twice, and the end of a program.

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use kit_contract::{Approval, Caller, Declared, ProgramOrder, UuidText, Wire};
use kit_ids::{Instant, MandateId, MerchantId};
use payments::{
    AllowProgramRequest, AnswerProgramPaymentRequest, EndProgramRequest,
    ListProgramPaymentsRequest, ListProgramsRequest, MovementNews, PayByProgramRequest, PaymentApi,
    RunRefusal, RunSent, Standing, op,
};
use serde_json::{Value, json};

use crate::stubs::money;
use crate::world::World;

const WALLET: &str = "wal_01m8qedc00e008000000000001";
const SHOP: &str = "mer_01m8qedc00e008000000000001";
const OTHER: &str = "mer_01m8qedc00e008000000000002";
const SOON: &str = "2026-12-01T09:05:00.000Z";

pub(crate) struct Robot(EcdsaKeyPair, SystemRandom);

impl Robot {
    #[allow(
        clippy::disallowed_methods,
        reason = "the library asks for its own source, which this signature does not use"
    )]
    pub(crate) fn new() -> Self {
        let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap();
        Self(pair, SystemRandom::new())
    }

    fn public(&self) -> String {
        base64(self.0.public_key().as_ref())
    }

    /// The request of one payment: the mandate, the shop, the amount and the number.
    fn order(&self, mandate: &str, shop: &str, units: i64, nth: u32) -> Value {
        self.order_until(mandate, shop, units, (nth, SOON))
    }

    fn order_until(
        &self,
        mandate: &str,
        shop: &str,
        units: i64,
        (nth, until): (u32, &str),
    ) -> Value {
        let order = UuidText::parse(&format!("00000000-0000-4000-9000-{nth:012x}")).unwrap();
        let statement = ProgramOrder {
            mandate: MandateId::parse(mandate).unwrap(),
            merchant: MerchantId::parse(shop).unwrap(),
            amount: money(units),
            order: &order,
            until: Instant::parse(until).unwrap(),
        };
        let signature = self.0.sign(&self.1, statement.statement().as_bytes());
        json!({"mandateId": mandate, "merchantId": shop, "amount": money(units).write(),
            "orderId": order.as_str(), "until": until,
            "signature": base64(signature.unwrap().as_ref())})
    }
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let byte = |nth: usize| u32::from(chunk.get(nth).copied().unwrap_or(0));
        let whole = byte(0) << 16 | byte(1) << 8 | byte(2);
        for nth in 0..4_usize {
            let six = usize::try_from(whole >> (18 - 6 * nth) & 63).unwrap();
            let there = nth <= chunk.len();
            out.push(if there { char::from(LETTERS[six]) } else { '=' });
        }
    }
    out
}

fn mandate(nth: u32) -> String {
    format!("mnd_01m8qedc00e0080000000{nth:05}")
}

/// What the person allows: 10,000 for one payment and 25,000 a day, 5,000 without a question.
fn terms(robot: &Robot, nth: u32) -> Value {
    json!({"mandateId": mandate(nth), "name": "My assistant", "publicKey": robot.public(),
        "source": {"walletId": WALLET}, "most": money(10_000).write(),
        "period": "PAYMENT_PROGRAM_PERIOD_DAILY", "periodMost": money(25_000).write(),
        "askAbove": money(5_000).write(), "merchants": [SHOP], "lastDay": "2027-05-31"})
}

async fn allow(world: &World, approval: u32, terms: Value) -> Result<Value, String> {
    let admitted = world.approved_plus::<op::AllowProgram>(approval, "mandate");
    let request = AllowProgramRequest::accept(terms).unwrap();
    let mut ctx = world.context();
    let answer = world.module.allow_program(&mut ctx, &admitted, request);
    answer
        .await
        .map(|a| a.program.write())
        .map_err(|e| format!("{e:?}"))
}

pub(crate) async fn pay(world: &World, order: Value) -> Result<Value, String> {
    let admitted = world.call::<op::PayByProgram>(Caller::Public);
    let request = PayByProgramRequest::accept(order).unwrap();
    let mut ctx = world.context();
    let answer = world.module.pay_by_program(&mut ctx, &admitted, request);
    answer
        .await
        .map(|a| a.write())
        .map_err(|e| format!("{e:?}"))
}

/// Whether the person accepts the payment; the state and the quote.
pub(crate) async fn decide(
    world: &World,
    payment: &str,
    accept: bool,
) -> Result<(String, String), String> {
    let admitted = world.call::<op::AnswerProgramPayment>(Caller::Customer);
    let value = json!({"paymentId": payment, "accept": accept});
    let request = AnswerProgramPaymentRequest::accept(value).unwrap();
    let mut ctx = world.context();
    let answer = world
        .module
        .answer_program_payment(&mut ctx, &admitted, request);
    let answer = answer.await.map_err(|e| format!("{e:?}"))?;
    let quote = answer.quote.map(|q| q.quote_id.to_string());
    Ok((state(&answer.payment.write()), quote.unwrap_or_default()))
}

fn state(payment: &Value) -> String {
    let word = payment["state"].as_str().unwrap();
    word.trim_start_matches("PAYMENT_PROGRAM_PAYMENT_STATE_")
        .to_lowercase()
}

async fn run(world: &World) -> usize {
    let mut ctx = world.context();
    world.module.run_programs(&mut ctx, 10).await.unwrap()
}

async fn payments(world: &World) -> Vec<Value> {
    let admitted = world.call::<op::ListProgramPayments>(Caller::Customer);
    let request = ListProgramPaymentsRequest::accept(json!({})).unwrap();
    let mut ctx = world.context();
    let list = world
        .module
        .list_program_payments(&mut ctx, &admitted, request);
    list.await
        .unwrap()
        .payments
        .iter()
        .map(Wire::write)
        .collect()
}

/// What `movement` says of a quote from now on.
fn movement(world: &World, quote: &str, news: Option<MovementNews>, may_follow: bool) {
    let movement = news.map(|news| ("mov_01m8qedc00e008000000000001".to_owned(), news));
    let standing = Standing {
        movement,
        may_follow,
    };
    world
        .stub
        .set(|s| s.standing.insert(quote.to_owned(), standing));
}

fn events(world: &World, kind: &str) -> String {
    let ask = format!("SELECT count(*) FROM payment.kit_outbox WHERE kind = 'payment.{kind}.v1'");
    world.db.ask(&ask)
}

async fn scene() -> (World, Robot) {
    let (world, robot) = (World::new().await, Robot::new());
    allow(&world, 1, terms(&robot, 1)).await.unwrap();
    (world, robot)
}

// Verifies: PMT-100, PMT-103, PMT-104.
#[tokio::test]
async fn a_program_pays_within_its_bounds_and_the_person_sees_it() {
    let (world, robot) = scene().await;
    // The completed movement is there when its quote is handed in.
    let quote = "qte_01m8qedc00e008000000000001";
    movement(&world, quote, Some(MovementNews::Completed), false);
    let order = robot.order(&mandate(1), SHOP, 5_000, 1);
    let paid = pay(&world, order.clone()).await.unwrap();
    assert_eq!(state(&paid), "paid");
    let put = world.stub.set(|s| s.programs[&mandate(1)].clone());
    assert_eq!(
        (put.period, put.most, put.merchants.len()),
        ("daily", money(10_000), 1)
    );
    // The same order again, under another key: the same payment, and nothing is sent.
    let again = pay(&world, order).await.unwrap();
    assert_eq!(again, paid);
    assert_eq!(world.stub.set(|s| (s.orders.len(), s.sends.len())), (1, 1));
    assert_eq!(events(&world, "programPaid"), "1");

    let seen = payments(&world).await;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["programName"], "My assistant");
    assert_eq!(seen[0]["merchantId"], SHOP);
    let admitted = world.call::<op::ListPrograms>(Caller::Customer);
    let mut ctx = world.context();
    let list = world
        .module
        .list_programs(&mut ctx, &admitted, ListProgramsRequest {});
    let list = list.await.unwrap().programs;
    assert_eq!(list.len(), 1);
    let shown = list[0].write();
    assert_eq!(shown["state"], "PAYMENT_PROGRAM_STATE_ACTIVE");
    assert_eq!(shown["periodMost"], money(25_000).write());
    let other = world.other::<op::ListPrograms>();
    let none = world
        .module
        .list_programs(&mut ctx, &other, ListProgramsRequest {});
    assert!(
        none.await.unwrap().programs.is_empty(),
        "the programs of another person"
    );
}

// Verifies: PMT-101, PMT-102, PMT-106.
#[tokio::test]
async fn everything_that_is_not_allowed_looks_the_same_and_leaves_nothing() {
    let (world, robot) = scene().await;
    let (thief, own) = (Robot::new(), mandate(1));
    let mut altered = robot.order(&own, SHOP, 100, 5);
    altered["amount"] = money(101).write();
    let mut moved = robot.order(&own, SHOP, 100, 5);
    moved["merchantId"] = json!(OTHER);
    let yesterday = "2026-12-01T08:59:59.000Z";
    let orders = [
        ("no such mandate", robot.order(&mandate(2), SHOP, 100, 5)),
        ("another key", thief.order(&own, SHOP, 100, 5)),
        ("another amount", altered),
        ("another shop than signed", moved),
        (
            "a shop that is not listed",
            robot.order(&own, OTHER, 100, 5),
        ),
        (
            "above the largest amount",
            robot.order(&own, SHOP, 10_001, 5),
        ),
        ("void", robot.order_until(&own, SHOP, 100, (5, yesterday))),
        (
            "counts too long",
            robot.order_until(&own, SHOP, 100, (5, "2026-12-02T09:00:01.000Z")),
        ),
    ];
    for (why, order) in orders {
        let refused = pay(&world, order).await.unwrap_err();
        assert_eq!(refused, "Module(WLT-1873 PROGRAM_NOT_ALLOWED)", "{why}");
    }
    assert_eq!(world.stub.set(|s| (s.orders.len(), s.sends.len())), (0, 0));
    assert_eq!(
        world.db.ask("SELECT count(*) FROM payment.program_payment"),
        "0"
    );

    // A number that was used for another payment is not this payment.
    world.stub.set(|s| s.no_quote = Some(RunRefusal::Refused));
    let refused = pay(&world, robot.order(&own, SHOP, 100, 5)).await.unwrap();
    assert_eq!(
        (state(&refused), refused["reason"].as_str()),
        ("refused".to_owned(), Some("refused"))
    );
    let other = pay(&world, robot.order(&own, SHOP, 200, 5))
        .await
        .unwrap_err();
    assert!(other.contains("KEY_REUSED"), "{other}");
    // Switched off for everybody.
    world.stub.rules.lock().unwrap().programs_max = 0;
    let off = pay(&world, robot.order(&own, SHOP, 100, 6))
        .await
        .unwrap_err();
    assert_eq!(off, "Module(WLT-1873 PROGRAM_NOT_ALLOWED)");
    let off = allow(&world, 7, terms(&robot, 7)).await.unwrap_err();
    assert!(off.contains("FEATURE_DISABLED"), "{off}");
}

// Verifies: PMT-105.
#[tokio::test]
async fn above_the_own_amount_the_person_decides_and_silence_is_a_no() {
    let (world, robot) = scene().await;
    let own = mandate(1);
    let asked = pay(&world, robot.order(&own, SHOP, 5_001, 1))
        .await
        .unwrap();
    assert_eq!(state(&asked), "waiting");
    assert_eq!(events(&world, "programAsked"), "1");
    // One question at a time; what needs none still passes.
    let second = pay(&world, robot.order(&own, SHOP, 6_000, 2)).await;
    assert_eq!(second.unwrap_err(), "Module(WLT-1874 PROGRAM_WAITS)");
    world.stub.set(|s| s.no_quote = Some(RunRefusal::Unfunded));
    let small = pay(&world, robot.order(&own, SHOP, 100, 3)).await.unwrap();
    assert_eq!(small["reason"], "no_funds");
    let id = asked["paymentId"].as_str().unwrap().to_owned();
    assert_eq!(decide(&world, &id, false).await.unwrap().0, "refused");
    for accept in [true, false] {
        let closed = decide(&world, &id, accept).await.unwrap_err();
        assert_eq!(closed, "Module(WLT-1875 PROGRAM_PAYMENT_CLOSED)");
    }

    // Accepted twice: one quote, so it can be paid once.
    let asked = pay(&world, robot.order(&own, SHOP, 6_000, 4))
        .await
        .unwrap();
    let id = asked["paymentId"].as_str().unwrap().to_owned();
    let (one, two) = tokio::join!(decide(&world, &id, true), decide(&world, &id, true));
    let (one, two) = (one.unwrap(), two.unwrap());
    assert_eq!(one, two);
    assert_eq!(one.0, "accepted");
    let declined = decide(&world, &id, false).await.unwrap_err();
    assert_eq!(declined, "Module(WLT-1875 PROGRAM_PAYMENT_CLOSED)");
    movement(&world, &one.1, None, true);
    assert_eq!(run(&world).await, 1);
    movement(&world, &one.1, Some(MovementNews::Completed), false);
    assert_eq!(run(&world).await, 1);
    assert_eq!(state(&payments(&world).await[0]), "paid");

    // Nobody answers, and a quote that is never approved.
    let silent = pay(&world, robot.order(&own, SHOP, 6_000, 5))
        .await
        .unwrap();
    assert_eq!(run(&world).await, 0);
    world.age(
        "payment.program_payment",
        "UPDATE payment.program_payment SET answer_until = transaction_timestamp() \
         WHERE state = 'waiting'",
    );
    let id = silent["paymentId"].as_str().unwrap().to_owned();
    let late = decide(&world, &id, true).await.unwrap_err();
    assert_eq!(late, "Module(WLT-1875 PROGRAM_PAYMENT_CLOSED)");
    assert_eq!(run(&world).await, 1);
    assert_eq!(payments(&world).await[0]["reason"], "no_answer");
    let asked = pay(&world, robot.order(&own, SHOP, 6_000, 6))
        .await
        .unwrap();
    let id = asked["paymentId"].as_str().unwrap().to_owned();
    decide(&world, &id, true).await.unwrap();
    assert_eq!(run(&world).await, 1);
    assert_eq!(payments(&world).await[0]["reason"], "not_approved");
    assert_eq!(world.stub.set(|s| s.sends.len()), 0);
}

// Verifies: PMT-102.
#[tokio::test(flavor = "multi_thread")]
async fn an_order_that_arrives_twice_or_without_an_answer_is_one_payment() {
    let (world, robot) = scene().await;
    let own = mandate(1);
    world.stub.set(|s| s.sending = Some(RunSent::Unknown));
    let quote = "qte_01m8qedc00e008000000000001";
    movement(&world, quote, None, true);
    let order = robot.order(&own, SHOP, 700, 1);
    let twice = tokio::join!(pay(&world, order.clone()), pay(&world, order.clone()));
    let (one, two) = (twice.0.unwrap(), twice.1.unwrap());
    assert_eq!((state(&one), &one), ("sending".to_owned(), &two));
    run(&world).await;
    world.stub.set(|s| s.sending = Some(RunSent::Taken));
    movement(&world, quote, Some(MovementNews::Started), true);
    run(&world).await;
    assert_eq!(state(&payments(&world).await[0]), "sending");
    movement(&world, quote, Some(MovementNews::Completed), true);
    run(&world).await;
    assert_eq!(run(&world).await, 0);
    let all = payments(&world).await;
    assert_eq!((all.len(), state(&all[0])), (1, "paid".to_owned()));
    let (keys, numbers) = world.stub.set(|s| {
        let keys: std::collections::BTreeSet<_> = s.sends.iter().cloned().collect();
        let numbers: std::collections::BTreeSet<_> = s.orders.iter().cloned().collect();
        (keys.len(), numbers.len())
    });
    assert_eq!(
        (keys, numbers),
        (1, 1),
        "one key and one number for the payment"
    );
    assert_eq!(events(&world, "programPaid"), "1");
}

// Verifies: PMT-104.
#[tokio::test]
async fn the_person_ends_a_program_at_once() {
    let (world, robot) = scene().await;
    let own = mandate(1);
    let asked = pay(&world, robot.order(&own, SHOP, 6_000, 1))
        .await
        .unwrap();
    world.stub.set(|s| s.no_quote = Some(RunRefusal::NoAnswer));
    let open = pay(&world, robot.order(&own, SHOP, 100, 2)).await.unwrap();
    assert_eq!(
        (state(&asked), state(&open)),
        ("waiting".to_owned(), "sending".to_owned())
    );
    let end = |foreign: bool| {
        let world = &world;
        async move {
            let admitted = if foreign {
                world.other::<op::EndProgram>()
            } else {
                world.call::<op::EndProgram>(Caller::Customer)
            };
            let request = EndProgramRequest::accept(json!({"mandateId": mandate(1)})).unwrap();
            let name = op::EndProgram::OPERATION.full_name;
            let mut ctx = world.context();
            ctx.transaction_boxed(kit_db::Cause::operation(name), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let ended = world.module.end_program(tx, admitted, request).await;
                    Ok::<_, kit_db::DbError>(ended.map_err(|e| format!("{e:?}")))
                })
            })
            .await
            .unwrap()
        }
    };
    let foreign = end(true).await.unwrap_err();
    assert!(foreign.contains("NOT_FOUND"), "{foreign}");
    for _ in 0..2 {
        let ended = end(false).await.unwrap().program.write();
        assert_eq!(ended["state"], "PAYMENT_PROGRAM_STATE_ENDED");
    }
    world.stub.set(|s| s.no_quote = None);
    assert_eq!(run(&world).await, 1);
    for payment in payments(&world).await {
        assert_eq!(payment["reason"], "ended", "{payment}");
    }
    let refused = pay(&world, robot.order(&own, SHOP, 100, 3)).await;
    assert_eq!(refused.unwrap_err(), "Module(WLT-1873 PROGRAM_NOT_ALLOWED)");
    let mut ctx = world.context();
    assert_eq!(world.module.end_mandates(&mut ctx, 10).await.unwrap(), 1);
    assert_eq!(world.stub.set(|s| s.ended.clone()), [own]);
    assert_eq!(world.stub.set(|s| s.sends.len()), 0);
}

// Verifies: PMT-100.
#[tokio::test]
async fn a_program_needs_the_stronger_approval_and_terms_with_an_end() {
    let (world, robot) = scene().await;
    // The stronger approval is asked for before the module sees the call.
    let access = op::AllowProgram::OPERATION.access;
    assert!(
        access.iter().all(|a| a.needs == [Approval::ApprovePlus]),
        "{access:?}"
    );
    let changes: [(&str, Value); 9] = [
        ("lastDay", json!("2026-11-30")),
        ("lastDay", json!("2027-12-02")),
        ("most", money(0).write()),
        ("periodMost", money(9_999).write()),
        ("askAbove", money(10_001).write()),
        ("merchants", json!([])),
        ("merchants", json!([SHOP, SHOP])),
        ("publicKey", json!("AAAA")),
        ("name", json!("My\u{200b}assistant")),
    ];
    for (nth, (field, value)) in (10_u32..).zip(changes) {
        let mut other = terms(&robot, nth);
        other[field] = value;
        let refused = allow(&world, nth, other).await.unwrap_err();
        let known = ["WLT-1876", "INVALID_REQUEST"];
        assert!(
            known.iter().any(|code| refused.contains(code)),
            "{field}: {refused}"
        );
    }
    // An approval serves once, the same request again changes nothing, and two are the most.
    let used = allow(&world, 1, terms(&robot, 2)).await.unwrap_err();
    assert!(used.contains("APPROVAL_REQUIRED"), "{used}");
    allow(&world, 1, terms(&robot, 1)).await.unwrap();
    allow(&world, 2, terms(&robot, 2)).await.unwrap();
    let third = allow(&world, 3, terms(&robot, 3)).await.unwrap_err();
    assert_eq!(third, "Module(WLT-1876 PROGRAM_TERMS)");
    assert_eq!(world.stub.set(|s| s.programs.len()), 2);
}

// Verifies: PMT-102, PMT-104.
#[tokio::test]
async fn the_database_keeps_what_was_allowed_and_decided() {
    let (world, robot) = scene().await;
    world.stub.set(|s| s.no_quote = Some(RunRefusal::Refused));
    pay(&world, robot.order(&mandate(1), SHOP, 100, 1))
        .await
        .unwrap();
    for statement in [
        "UPDATE payment.program SET most = 1000000, period_most = 1000000",
        "UPDATE payment.program SET executions = 0",
        "UPDATE payment.program SET public_key = public_key || ''::bytea, name = 'x'",
        "UPDATE payment.program_payment SET state = 'sending', reason = NULL",
        "UPDATE payment.program_payment SET amount = 1",
        "DELETE FROM payment.program_payment",
        "DELETE FROM payment.program",
    ] {
        world.by_hand(statement).expect_err(statement);
    }
}
