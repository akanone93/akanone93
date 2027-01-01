// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Adjustments: who may sign, how often, over what, and that money moves once.

use kit_contract::{Code, EntityRef, Halt, Refusal, UuidText};
use kit_money::{Currency, Money};
use operations::{
    ApproveAdjustmentRequest, EnterAmountRequest, GetAdjustmentRequest, OpsAdjustment,
    OpsAdjustmentState, OpsApi, OpsError, OpsLine, OpsSide, PrepareAdjustmentRequest, op,
};

use crate::world::{CHANGE, HOUSE, ME, OTHER, PARTY, THIRD, WALLET, World, staff, twice_over};

const FOURTH: &str = "stf_01m8qedc00e008000000000005";
const PREPARE: &str = "wallet.ops.adjust.prepare";
const FIRST_RIGHT: &str = "wallet.ops.adjust.approve";
const HIGH_RIGHT: &str = "wallet.ops.adjust.approve_high";

fn xaf(minor: i64) -> Money {
    Money::new(Currency::parse("XAF").unwrap(), minor)
}

fn line(account: &str, side: OpsSide, amount: i64) -> OpsLine {
    OpsLine {
        account_id: UuidText::parse(account).unwrap(),
        side,
        amount: xaf(amount),
    }
}

fn request(from: &str, to: &str, amount: i64) -> PrepareAdjustmentRequest {
    PrepareAdjustmentRequest {
        lines: vec![
            line(from, OpsSide::Debit, amount),
            line(to, OpsSide::Credit, amount),
        ],
        reason_code: Code::parse("compensation").unwrap(),
        evidence: vec![EntityRef::parse("mov_01m8qedc00e008000000000001").unwrap()],
        case_id: Code::parse("cas_01m8qedc00e008000000000001").unwrap(),
    }
}

async fn prepare(
    world: &World,
    person: &str,
    request: PrepareAdjustmentRequest,
) -> Result<OpsAdjustment, Halt<OpsError>> {
    let admitted = staff::<op::PrepareAdjustment>(person, &[PREPARE]);
    let mut context = world.context();
    let answer = world
        .module
        .prepare_adjustment(&mut context, &admitted, request)
        .await;
    answer.map(|a| a.adjustment)
}

async fn compensate(world: &World, person: &str, amount: i64) -> OpsAdjustment {
    let request = request(HOUSE, WALLET, amount);
    prepare(world, person, request).await.unwrap()
}

fn is(found: &Result<OpsAdjustment, Halt<OpsError>>, wanted: OpsError) -> bool {
    let wanted: Halt<OpsError> = wanted.into();
    found.as_ref().err().map(|e| format!("{e:?}")) == Some(format!("{wanted:?}"))
}

async fn enter(
    world: &World,
    person: &str,
    id: &UuidText,
    amount: i64,
) -> Result<bool, Refusal<OpsError>> {
    let admitted = staff::<op::EnterAmount>(person, &[FIRST_RIGHT]);
    let request = EnterAmountRequest {
        adjustment_id: id.clone(),
        amount: xaf(amount),
    };
    let mut context = world.context();
    let module = &world.module;
    context
        .transaction_boxed(kit_db::Cause::operation("ops.EnterAmount"), |tx| {
            let (admitted, request) = (&admitted, request.clone());
            Box::pin(async move {
                match module.enter_amount(tx, admitted, request).await {
                    Ok(answer) => Ok(Ok(answer.equal)),
                    Err(refusal) => Err(Stop::Refused(refusal)),
                }
            })
        })
        .await
        .unwrap_or_else(|stop| match stop {
            Stop::Refused(refusal) => Err(refusal),
            Stop::Database(error) => panic!("{error:?}"),
        })
}

enum Stop {
    Refused(Refusal<OpsError>),
    Database(kit_db::DbError),
}

impl From<kit_db::DbError> for Stop {
    fn from(error: kit_db::DbError) -> Self {
        Self::Database(error)
    }
}

async fn sign(
    world: &World,
    person: &str,
    right: &str,
    id: &UuidText,
) -> Result<OpsAdjustment, Halt<OpsError>> {
    let over = world.kept_digest(&id.to_string());
    sign_over(world, person, right, id, over).await
}

async fn sign_over(
    world: &World,
    person: &str,
    right: &str,
    id: &UuidText,
    over: [u8; 32],
) -> Result<OpsAdjustment, Halt<OpsError>> {
    let admitted = twice_over::<op::ApproveAdjustment>(person, &[FIRST_RIGHT, right], over);
    let request = ApproveAdjustmentRequest {
        adjustment_id: id.clone(),
        change_id: kit_ids::StaffChangeId::parse(CHANGE).unwrap(),
        reason: Code::parse("sample").unwrap(),
    };
    let mut context = world.context();
    let answer = world
        .module
        .approve_adjustment(&mut context, &admitted, request)
        .await;
    answer.map(|a| a.adjustment)
}

fn posted(world: &World) -> usize {
    let asked = world.others.asked.lock().unwrap();
    asked
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

// Verifies: OPS-060, OPS-061, OPS-064, OPS-065.
// Example: OPS-064/a, OPS-065/a.
#[tokio::test]
async fn what_may_not_be_prepared() {
    let world = World::new().await;
    let good = request(HOUSE, WALLET, 500);
    let mut unbalanced = good.clone();
    unbalanced.lines[0].amount = xaf(501);
    let mut single = good.clone();
    single.lines.truncate(1);
    let mut bare = good.clone();
    bare.evidence.clear();
    let mut reason = good.clone();
    reason.reason_code = Code::parse("gift").unwrap();
    let wrong_pair = request(WALLET, "00000000-0000-4000-8000-000000000003", 5);
    for bad in [unbalanced, single, bare, reason, wrong_pair] {
        let found = prepare(&world, ME, bad).await;
        assert!(is(&found, OpsError::AdjustmentInvalid), "{found:?}");
    }
    *world.others.balance.lock().unwrap() = Some(300);
    let found = prepare(&world, ME, request(WALLET, HOUSE, 500)).await;
    assert!(is(&found, OpsError::AdjustmentFunds), "{found:?}");
    *world.others.refundable.lock().unwrap() = true;
    let found = prepare(&world, ME, good).await;
    assert!(is(&found, OpsError::UseOtherCorrection), "{found:?}");
    let kept = "SELECT count(*) FROM operations.adjustment";
    assert_eq!(world.db.ask(kept), "0");
}

// Verifies: OPS-062, OPS-067, OPS-069.
// Example: OPS-069/a, OPS-067/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_signer_enters_the_amount_first_and_money_moves_once() {
    let world = World::new().await;
    let made = compensate(&world, ME, 500).await;
    assert_eq!(made.balances.len(), 2);
    let id = made.adjustment_id.clone();
    let admitted = staff::<op::GetAdjustment>(OTHER, &[FIRST_RIGHT]);
    let get = GetAdjustmentRequest {
        adjustment_id: id.clone(),
    };
    let mut context = world.context();
    let seen = world
        .module
        .get_adjustment(&mut context, &admitted, get)
        .await
        .unwrap()
        .adjustment;
    assert!(seen.amount.is_none() && seen.lines.is_empty() && seen.preview_hash.is_none());
    let unread = sign(&world, OTHER, FIRST_RIGHT, &id).await;
    assert!(is(&unread, OpsError::AmountNotConfirmed), "{unread:?}");
    assert!(!enter(&world, THIRD, &id, 50).await.unwrap());
    assert!(!enter(&world, THIRD, &id, 50).await.unwrap());
    assert!(enter(&world, THIRD, &id, 500).await.is_err());
    let used_up = sign(&world, THIRD, FIRST_RIGHT, &id).await;
    assert!(is(&used_up, OpsError::AmountNotConfirmed), "{used_up:?}");
    for person in [OTHER, FOURTH] {
        assert!(enter(&world, person, &id, 500).await.unwrap());
    }
    let (first, second) = tokio::join!(
        sign(&world, OTHER, FIRST_RIGHT, &id),
        sign(&world, FOURTH, FIRST_RIGHT, &id)
    );
    for done in [first.unwrap(), second.unwrap()] {
        assert_eq!(done.state, OpsAdjustmentState::Posted);
    }
    assert_eq!(posted(&world), 1);
    // Verifies: OPS-068.
    let today = world
        .db
        .ask("SELECT (extract(epoch FROM date_trunc('day', now(), 'UTC')) * 1000)::bigint");
    let from = kit_ids::Instant::from_unix_millis(today.trim().parse().unwrap()).unwrap();
    let report = world
        .module
        .adjustment_report(&mut world.context(), from)
        .await
        .unwrap();
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].state, "posted");
    assert_eq!(report[0].persons.first().map(String::as_str), Some(ME));
    let events = "SELECT count(*) FROM operations.kit_outbox";
    assert_eq!(world.db.ask(events), "1");
}

// Verifies: OPS-063, OPS-067.
// Example: OPS-063/a.
#[tokio::test]
async fn parts_of_a_sum_above_the_limit_need_the_third_signature() {
    let world = World::new().await;
    let one = compensate(&world, ME, 600).await;
    // The second part, by another preparer, for the same customer.
    let two = compensate(&world, THIRD, 600).await;
    for id in [&one.adjustment_id, &two.adjustment_id] {
        assert!(enter(&world, OTHER, id, 600).await.unwrap());
        assert!(enter(&world, FOURTH, id, 600).await.unwrap());
        let half = sign(&world, OTHER, FIRST_RIGHT, id).await.unwrap();
        assert_eq!(half.state, OpsAdjustmentState::SecondApproved);
        let again = sign(&world, OTHER, FIRST_RIGHT, id).await.unwrap();
        assert_eq!(again.state, OpsAdjustmentState::SecondApproved);
        assert!(sign(&world, FOURTH, FIRST_RIGHT, id).await.is_err());
    }
    assert_eq!(posted(&world), 0);
    let done = sign(&world, FOURTH, HIGH_RIGHT, &two.adjustment_id).await;
    assert_eq!(done.unwrap().state, OpsAdjustmentState::Posted);
    assert_eq!(posted(&world), 1);
}

// Verifies: OPS-063, OPS-066.
#[tokio::test]
async fn maker_receiver_and_relatives_do_not_sign_and_the_database_holds_it() {
    let world = World::new().await;
    let made = compensate(&world, ME, 500).await;
    let id = made.adjustment_id.clone();
    let maker = sign(&world, ME, FIRST_RIGHT, &id).await;
    assert!(is(&maker, OpsError::OwnDecision), "{maker:?}");
    let links = [(OTHER, PARTY), (THIRD, "pty_x"), (ME, "pty_x")];
    let links: Vec<String> = links
        .iter()
        .map(|(person, party)| {
            format!(
                "INSERT INTO operations.staff_link (id, person_id, party_id, kind, unit, from_at)
                 VALUES (gen_random_uuid(), '{person}', '{party}', 'relative', 'south', now())"
            )
        })
        .collect();
    crate::interface::seed(&world, &links);
    let receiver = sign(&world, OTHER, FIRST_RIGHT, &id).await;
    assert!(is(&receiver, OpsError::OwnOrRelatedRecord), "{receiver:?}");
    let relative = sign(&world, THIRD, FIRST_RIGHT, &id).await;
    assert!(is(&relative, OpsError::OwnDecision), "{relative:?}");
    for statement in [
        "UPDATE operations.adjustment SET amount = 9999".to_owned(),
        format!("UPDATE operations.adjustment SET state = 'approved', first_approver = '{ME}'"),
        format!("UPDATE operations.adjustment SET state = 'approved', first_approver = '{FOURTH}'"),
        "UPDATE operations.adjustment SET state = 'posted', movement_id = 'mov_x'".to_owned(),
    ] {
        assert!(
            crate::queue::write_as_the_module(&world, &statement).is_err(),
            "{statement}"
        );
    }
    assert_eq!(posted(&world), 0);
}

// Verifies: OPS-064, OPS-067, OPS-035.
#[tokio::test]
async fn funds_are_checked_again_and_a_lost_answer_books_nothing_twice() {
    let world = World::new().await;
    let made = prepare(&world, ME, request(WALLET, HOUSE, 500))
        .await
        .unwrap();
    let id = made.adjustment_id.clone();
    assert!(enter(&world, OTHER, &id, 500).await.unwrap());
    *world.others.balance.lock().unwrap() = Some(100);
    let short = sign(&world, OTHER, FIRST_RIGHT, &id).await;
    assert!(is(&short, OpsError::AdjustmentFunds), "{short:?}");
    *world.others.balance.lock().unwrap() = None;
    *world.others.lost.lock().unwrap() = 1;
    // What two persons have signed is another journal (`OPS-062`).
    let other = sign_over(&world, OTHER, FIRST_RIGHT, &id, [7; 32]).await;
    assert!(is(&other, OpsError::ProposalStale));
    let open = sign(&world, OTHER, FIRST_RIGHT, &id).await.unwrap();
    assert_eq!(open.state, OpsAdjustmentState::Approved);
    let mut context = world.context();
    world.module.tick(&mut context).await.unwrap();
    let done = sign(&world, OTHER, FIRST_RIGHT, &id).await.unwrap();
    assert_eq!(done.state, OpsAdjustmentState::Posted);
    assert_eq!(posted(&world), 1);
}
