// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Closing a relationship, and what an attacker tries.

use kit_contract::shared::closure::{Obligation, ObligationKind};
use kit_contract::testing::{self, Ask};
use kit_contract::{Admitted, Approval, Assurance, Caller, Declared, Halt, Token};
use kit_ids::{CaseId, PartyId};
use onboarding::{
    CancelClosureRequest, EndStep, Notice, OnboardingApi, OnboardingClosure,
    OnboardingClosureState, OnboardingError, OnboardingObligation, RequestClosureRequest, op,
};

use crate::world::{DEVICE, FIRST_STAFF, Phone, SECOND_STAFF, World, code, hex_of, refused_with};

fn me() -> Phone {
    Phone {
        device: DEVICE,
        level: Assurance::Al3,
        party: Some(PartyId::parse(testing::PERSON).unwrap()),
    }
}

fn stranger() -> Phone {
    Phone {
        party: Some(PartyId::parse("pty_01jv000000e00800000000000m").unwrap()),
        ..me()
    }
}

fn owed(kind: ObligationKind, action: &str) -> Obligation {
    Obligation {
        kind,
        reference: None,
        action: code(action),
    }
}

async fn ask(
    world: &World,
    admitted: Admitted<op::RequestClosure>,
    party: Option<&str>,
    reason: Option<&str>,
) -> Result<OnboardingClosure, String> {
    let request = RequestClosureRequest {
        party_id: party.map(|p| PartyId::parse(p).unwrap()),
        reason_class: reason.map(code),
    };
    let mut context = world.context();
    let done = world
        .module
        .request_closure(&mut context, &admitted, request)
        .await;
    done.map(|d| d.closure).map_err(|r| format!("{r:?}"))
}

async fn close(world: &World) -> Result<OnboardingClosure, String> {
    ask(
        world,
        world.customer::<op::RequestClosure>(me()),
        None,
        None,
    )
    .await
}

/// The institution's request, by two members of staff.
async fn institution(world: &World, reason: Option<&str>) -> Result<OnboardingClosure, String> {
    let admitted = world.staff::<op::RequestClosure>(FIRST_STAFF, true);
    ask(world, admitted, Some(testing::PERSON), reason).await
}

async fn cancel(
    world: &World,
    phone: Phone,
    closure: CaseId,
    etag: &Token,
) -> Result<OnboardingClosure, String> {
    let request = CancelClosureRequest {
        closure_id: closure,
        etag: etag.clone(),
        reason_code: None,
    };
    let admitted = world.customer::<op::CancelClosure>(phone);
    let mut context = world.context();
    let done = world
        .module
        .cancel_closure(&mut context, &admitted, request)
        .await;
    done.map(|d| d.closure).map_err(|r| format!("{r:?}"))
}

/// Lets the wait or notice pass.
fn pass(world: &World) {
    world.tamper(
        "SET LOCAL session_replication_role = replica; \
         UPDATE onboarding.closure SET created_at = created_at - interval '61 days', \
         effective_at = effective_at - interval '61 days', \
         restrict_asked_at = restrict_asked_at - interval '61 days'",
    );
}

fn state(world: &World) -> String {
    world
        .db
        .ask("SELECT string_agg(state, ',') FROM onboarding.closure")
}

fn events(world: &World, kind: &str) -> String {
    world.db.ask(&format!(
        "SELECT count(*) FROM onboarding.kit_outbox WHERE kind = 'onboarding.{kind}.v1'"
    ))
}

/// The obligations that refuse the customer's request.
async fn blocked(world: &World) -> Vec<OnboardingObligation> {
    let request = RequestClosureRequest {
        party_id: None,
        reason_class: None,
    };
    let admitted = world.customer::<op::RequestClosure>(me());
    let mut context = world.context();
    let done = world
        .module
        .request_closure(&mut context, &admitted, request)
        .await;
    match done {
        Err(Halt::Module(OnboardingError::ClosureBlocked { obligations })) => obligations,
        other => panic!("{other:?}"),
    }
}

// Verifies: ONB-070, ONB-071. Example: ONB-071/a.
#[tokio::test]
async fn an_obligation_or_a_silent_participant_refuses() {
    let world = World::new().await;
    world.fake.state().obligations = vec![
        owed(ObligationKind::Balance, "wallet.Send"),
        owed(ObligationKind::Card, "cards.CancelCard"),
        owed(ObligationKind::Loan, "lending.Repay"),
        owed(ObligationKind::PendingPayment, "payments.GetPayment"),
    ];
    let found = blocked(&world).await;
    let kinds: Vec<_> = found
        .iter()
        .map(|o| (o.kind.as_str(), o.next_step.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("balance", "wallet.Send"),
            ("card", "cards.CancelCard"),
            ("loan", "lending.Repay"),
            ("pending_payment", "payments.GetPayment"),
        ]
    );
    world.fake.state().obligations.clear();
    world.fake.state().silent = true;
    assert_eq!(blocked(&world).await.len(), 1, "silence is an obligation");
    assert_eq!(state(&world), "");
    assert_eq!(world.fake.state().restricted.len(), 0);
    // A reason of the institution is none of the customer's.
    world.fake.state().silent = false;
    let admitted = world.customer::<op::RequestClosure>(me());
    let other = ask(&world, admitted, None, Some("risk_decision")).await;
    refused_with(other, "INVALID_REQUEST");
    let admitted = world.customer::<op::RequestClosure>(me());
    let other = ask(
        &world,
        admitted,
        Some("pty_01jv000000e00800000000000m"),
        None,
    )
    .await;
    refused_with(other, "NOT_FOUND");
}

// Verifies: ONB-072, ONB-073. Example: ONB-073/a.
#[tokio::test]
async fn a_waiting_closing_restricts_and_only_its_customer_undoes_it() {
    let world = World::new().await;
    let closure = close(&world).await.unwrap();
    assert_eq!(closure.state, OnboardingClosureState::Waiting);
    assert!(world.fake.state().restricted.contains(&closure.id));
    assert_eq!(events(&world, "closureRequested"), "1");
    let wait = "SELECT extract(day FROM effective_at - created_at) FROM onboarding.closure";
    assert_eq!(world.db.ask(wait), "14");
    let foreign = cancel(&world, stranger(), closure.id, &closure.etag).await;
    refused_with(foreign, "NOT_FOUND");
    world.sweep().await;
    assert_eq!(state(&world), "waiting");
    let undone = cancel(&world, me(), closure.id, &closure.etag)
        .await
        .unwrap();
    assert_eq!(undone.state, OnboardingClosureState::Cancelled);
    assert_eq!(world.fake.state().restricted.len(), 0);
    assert_eq!(events(&world, "closureCancelled"), "1");
    pass(&world);
    world.sweep().await;
    assert_eq!(state(&world), "cancelled");
    assert_eq!(world.fake.state().asked.len(), 0);
    let again = cancel(&world, me(), closure.id, &undone.etag).await;
    refused_with(again, "NOT_ALLOWED");
}

// Verifies: ONB-072, ONB-074.
#[tokio::test(flavor = "multi_thread")]
async fn two_requests_at_once_make_one_closing_that_ends_every_step_once() {
    use EndStep::{Cards, Deletion, Others, Party, Sessions, Wallets};
    let world = World::new().await;
    let (a, b) = tokio::join!(close(&world), close(&world));
    assert_eq!(
        usize::from(a.is_ok()) + usize::from(b.is_ok()),
        1,
        "{a:?} {b:?}"
    );
    let closure = a.or(b).unwrap();
    assert_eq!(state(&world), "waiting");
    pass(&world);
    world.sweep().await;
    world.sweep().await;
    assert_eq!(state(&world), "closed");
    let asked: Vec<EndStep> = world.fake.state().asked.iter().map(|a| a.0).collect();
    assert_eq!(asked, [Wallets, Cards, Others, Sessions, Party, Deletion]);
    assert!(world.fake.state().history.is_some());
    assert!(world.fake.state().told.contains(&Notice::Closed));
    assert_eq!(events(&world, "closed"), "1");
    let late = cancel(&world, me(), closure.id, &closure.etag).await;
    refused_with(late, "NOT_ALLOWED");
}

// Verifies: ONB-075.
#[tokio::test]
async fn money_that_comes_during_the_wait_cancels_the_customers_closing() {
    let world = World::new().await;
    close(&world).await.unwrap();
    world.fake.state().obligations = vec![owed(ObligationKind::Balance, "wallet.Send")];
    pass(&world);
    world.sweep().await;
    assert_eq!(state(&world), "cancelled");
    let fake = world.fake.state();
    assert!(fake.asked.is_empty() && fake.restricted.is_empty());
    assert!(fake.told.contains(&Notice::ClosingHeld));
    assert_eq!(fake.held, 1);
}

// Verifies: ONB-074, ONB-075.
#[tokio::test]
async fn silence_at_the_end_neither_closes_nor_cancels() {
    for owes in [false, true] {
        let world = World::new().await;
        close(&world).await.unwrap();
        world.fake.state().silent = true;
        pass(&world);
        world.sweep().await;
        world.sweep().await;
        assert_eq!(state(&world), "waiting");
        assert_eq!(world.fake.state().asked.len(), 0);
        assert!(!world.fake.state().told.contains(&Notice::ClosingHeld));
        world.fake.state().silent = false;
        if owes {
            world.fake.state().obligations = vec![owed(ObligationKind::Balance, "wallet.Send")];
        }
        world.sweep().await;
        assert_eq!(state(&world), if owes { "cancelled" } else { "closed" });
        let told = world.fake.state().told.contains(&Notice::ClosingHeld);
        assert_eq!(told, owes);
    }
}

// Verifies: ONB-081.
#[tokio::test]
async fn a_silent_module_keeps_the_closing_open_and_is_named_to_staff_once() {
    for at_the_end in [false, true] {
        let world = World::new().await;
        close(&world).await.unwrap();
        // A minute after it took effect nobody is told yet.
        world.tamper(
            "SET LOCAL session_replication_role = replica; \
             UPDATE onboarding.closure SET created_at = created_at - interval '60 days', \
             effective_at = transaction_timestamp() - interval '1 minute', \
             restrict_asked_at = restrict_asked_at - interval '60 days'",
        );
        if at_the_end {
            world.fake.state().lost = Some(EndStep::Cards);
        } else {
            world.fake.state().silent = true;
        }
        let open = if at_the_end { "closing" } else { "waiting" };
        world.sweep().await;
        assert_eq!(state(&world), open);
        assert_eq!(world.fake.state().silent_told.len(), 0);
        let named = if at_the_end { "cards" } else { "savings" };
        let silent = "SELECT array_to_string(silent, ',') FROM onboarding.closure";
        assert_eq!(world.db.ask(silent), named);
        pass(&world);
        for _ in 0..3 {
            world.sweep().await;
        }
        assert_eq!(state(&world), open);
        assert_eq!(world.fake.state().silent_told, [named]);
        world.fake.state().silent = false;
        world.fake.state().lost = None;
        world.sweep().await;
        assert_eq!(state(&world), "closed");
        assert_eq!(world.fake.state().silent_told, [named]);
    }
}

// Verifies: ONB-074, ONB-075.
#[tokio::test]
async fn money_between_the_check_and_the_close_ends_nothing() {
    let world = World::new().await;
    close(&world).await.unwrap();
    world.fake.state().later = vec![owed(ObligationKind::PendingPayment, "payments.GetPayment")];
    pass(&world);
    world.sweep().await;
    world.sweep().await;
    assert_eq!(state(&world), "closing");
    assert_eq!(world.fake.state().asked.len(), 0);
    assert_eq!(world.fake.state().held, 1);
    world.fake.state().obligations.clear();
    world.sweep().await;
    assert_eq!(state(&world), "closed");
}

// Verifies: ONB-074.
#[tokio::test]
async fn a_stop_after_any_step_repeats_it_with_the_same_key() {
    use EndStep::{Cards, Deletion, Others, Party, Sessions, Wallets};
    for lost in [Wallets, Cards, Others, Sessions, Party, Deletion] {
        let world = World::new().await;
        close(&world).await.unwrap();
        world.fake.state().lost = Some(lost);
        pass(&world);
        world.sweep().await;
        let expected = if lost == Deletion {
            "closed"
        } else {
            "closing"
        };
        assert_eq!(state(&world), expected, "{lost:?}");
        let last = world.fake.state().asked.last().copied().unwrap();
        assert_eq!(last.0, lost, "nothing after an unknown step");
        world.fake.state().lost = None;
        world.sweep().await;
        world.sweep().await;
        assert_eq!(state(&world), "closed");
        let fake = world.fake.state();
        assert_eq!(fake.ended.len(), 6, "{lost:?}: one effect for each step");
        assert_eq!(fake.asked.len(), 7, "{lost:?}");
        assert_eq!(fake.asked.iter().filter(|a| **a == last).count(), 2);
    }
}

fn staff_with(approval: &[Approval]) -> Option<Admitted<op::RequestClosure>> {
    let ask = Ask::new(<op::RequestClosure as Declared>::OPERATION, Caller::Staff).unwrap();
    Admitted::check(&ask.showing(approval).call().unwrap()).ok()
}

// Verifies: ONB-076, ONB-075.
#[tokio::test]
async fn the_institution_needs_a_reason_two_persons_and_notice() {
    let world = World::new().await;
    // One person alone is not admitted.
    assert!(staff_with(&[Approval::Permission, Approval::Reason]).is_none());
    refused_with(institution(&world, None).await, "INVALID_REQUEST");
    refused_with(institution(&world, Some("moved")).await, "INVALID_REQUEST");
    for relative in [FIRST_STAFF, SECOND_STAFF, testing::OTHER_STAFF] {
        world.fake.state().related = vec![kit_ids::StaffId::parse(relative).unwrap()];
        let done = institution(&world, Some("inactivity")).await;
        if done.is_ok() {
            // Not one of the two who sign: the request stands.
            assert_eq!(relative, testing::OTHER_STAFF);
            break;
        }
        refused_with(done, "NOT_ALLOWED");
    }
    let closure = world.db.ask("SELECT id FROM onboarding.closure");
    assert_ne!(closure, "");
    let notice = "SELECT extract(day FROM effective_at - created_at) FROM onboarding.closure";
    assert_eq!(world.db.ask(notice), "60");
    // Nothing is restricted while the customer has the notice to settle.
    assert_eq!(world.fake.state().restricted.len(), 0);
    let id = CaseId::from_bytes(
        u128::from_str_radix(&closure.replace('-', ""), 16)
            .unwrap()
            .to_be_bytes(),
    )
    .unwrap();
    assert_eq!(hex_of(&id.to_bytes()), closure.replace('-', ""));
    let etag = Token::parse("1").unwrap();
    refused_with(cancel(&world, me(), id, &etag).await, "NOT_ALLOWED");
    world.fake.state().obligations = vec![owed(ObligationKind::Balance, "wallet.Send")];
    pass(&world);
    world.sweep().await;
    world.sweep().await;
    assert_eq!(state(&world), "waiting");
    assert_eq!(world.fake.state().held, 1);
    assert_eq!(world.fake.state().restricted.len(), 0);
    assert!(world.fake.state().told.contains(&Notice::ClosingHeld));
    world.fake.state().obligations.clear();
    world.sweep().await;
    assert_eq!(state(&world), "closed");
}

// Verifies: ONB-072, ONB-074, ONB-076.
#[tokio::test]
async fn the_database_refuses_a_shortcut() {
    let world = World::new().await;
    let as_module = |statement: &str| {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'onboarding.RequestClosure', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE onboarding_write";
        world
            .db
            .psql("onboarding", &["BEGIN", cause, role, statement, "COMMIT"])
    };
    let add = |party: &str, initiator: &str, by: &str, second: &str, notice: i64| {
        format!(
            "INSERT INTO onboarding.closure (id, party_id, initiator, reason_class, state, \
             requested_by, second_by, notice_ms, effective_at) VALUES (gen_random_uuid(), \
             '{party}', '{initiator}', 'inactivity', 'waiting', '{by}', {second}, {notice}, \
             transaction_timestamp() + {notice} * interval '1 millisecond')"
        )
    };
    let customer = "customer_choice";
    let mine = add("pty_a", "customer", "pty_a", "NULL", 1000).replace("inactivity", customer);
    for wrong in [
        add("pty_a", "institution", "stf_1", "NULL", 1000),
        add("pty_a", "institution", "stf_1", "'stf_1'", 1000),
        add("pty_a", "institution", "stf_1", "'stf_2'", 0),
        add("pty_a", "institution", "stf_1", "'stf_2'", 1000).replace("'inactivity'", "NULL"),
        add("pty_a", "customer", "pty_b", "NULL", 1000).replace("inactivity", customer),
        mine.replace(
            "transaction_timestamp() + 1000",
            "transaction_timestamp() + 1",
        ),
    ] {
        let error = as_module(&wrong).unwrap_err();
        assert!(error.contains("23514"), "{wrong}: {error}");
    }
    as_module(&mine).unwrap();
    let error = as_module(&mine).unwrap_err();
    assert!(error.contains("23505"), "{error}");
    let refused = |statement: &str, text: &str| {
        let error = as_module(statement).unwrap_err();
        assert!(error.contains("WC003") && error.contains(text), "{error}");
    };
    let set = |change: &str| format!("UPDATE onboarding.closure SET {change}");
    refused(&set("state = 'closed'"), "not drawn");
    refused(
        &set("state = 'closing', restricted = true, checked_at = transaction_timestamp()"),
        "second check",
    );
    refused(&set("effective_at = created_at"), "does not change");
    let step = "INSERT INTO onboarding.closure_step (closure_id, position, step, key) \
                SELECT id, 1, 'wallets', gen_random_uuid() FROM onboarding.closure";
    refused(step, "closing that runs");
    pass(&world);
    refused(&set("state = 'closing', restricted = true"), "second check");
    as_module(&set(
        "state = 'closing', restricted = true, checked_at = transaction_timestamp()",
    ))
    .unwrap();
    refused(
        &set("state = 'closed', history_until = now()"),
        "every step",
    );
    as_module(step).unwrap();
    let done = "UPDATE onboarding.closure_step SET asked_at = now(), done_at = now()";
    refused(done, "in its order");
    refused(
        "UPDATE onboarding.closure_step SET key = gen_random_uuid()",
        "does not change",
    );
}

// Verifies: ARC-055, ONB-070.
#[tokio::test]
async fn a_key_of_a_closing_takes_no_other_content_and_no_other_party() {
    let world = World::new().await;
    let admitted = world.customer::<op::RequestClosure>(me());
    let mut context = world.context();
    let mut send = async |party: Option<&str>, reason: &str| {
        let request = RequestClosureRequest {
            party_id: party.map(|p| PartyId::parse(p).unwrap()),
            reason_class: Some(code(reason)),
        };
        let done = world
            .module
            .request_closure(&mut context, &admitted, request)
            .await;
        done.map(|d| d.closure.id).map_err(|r| format!("{r:?}"))
    };
    let first = send(None, "moved").await.unwrap();
    assert_eq!(send(None, "moved").await, Ok(first));
    refused_with(send(None, "cost").await, "KEY_REUSED");
    let theirs = Some("pty_01jv000000e00800000000000m");
    refused_with(send(theirs, "moved").await, "NOT_FOUND");
}
