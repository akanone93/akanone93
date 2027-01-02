// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a quote tells, the order of the checks, and money on its way outside.

use std::sync::atomic::Ordering;

use kit_contract::{Code, EntityRef, Halt, Refusal, Wire};
use movement::{
    ApprovalRule, Barred, Class, Movement, MovementApi, MovementEndpoint, MovementEndpointKind,
    MovementError, MovementOutcome, MovementQuote, MovementState, QuoteRequest, op,
};

use crate::outside::rules;
use crate::sea::{BANK, Say, route, uuid};
use crate::world::{Person, World, code, key, money};

pub(crate) fn endpoint(kind: MovementEndpointKind, reference: &str) -> MovementEndpoint {
    MovementEndpoint {
        kind,
        reference: Some(EntityRef::parse(reference).unwrap()),
        account_id: None,
        account_code: None,
    }
}

/// A quote through the interface, as a caller of the module asks for it.
pub(crate) async fn quoted(
    world: &World,
    who: &Person,
    (kind, to): (&str, MovementEndpoint),
    units: i64,
    reference: Option<&str>,
) -> Result<MovementQuote, Halt<MovementError>> {
    let request = QuoteRequest {
        movement_type: code(kind),
        source: endpoint(MovementEndpointKind::Wallet, &who.wallet.to_string()),
        destination: to,
        amount_mode: movement::MovementAmountMode::Send,
        amount: money(units),
        parts: Vec::new(),
        structured_reference: reference.map(|text| Code::parse(text).unwrap()),
        second_person: None,
        service_step: false,
        parent_id: None,
        relation: None,
        mandate: None,
        counter: None,
        counter_receiver: None,
    };
    let call = world
        .admitted::<op::Quote>(who, None, key(world.next()))
        .unwrap();
    let mut context = world.context();
    let answer = MovementApi::quote(&world.engine, &mut context, &call, request).await?;
    Ok(answer.quote)
}

pub(crate) fn wallet(of: &Person) -> MovementEndpoint {
    endpoint(MovementEndpointKind::Wallet, &of.wallet.to_string())
}

fn warned(quote: &MovementQuote) -> Vec<String> {
    quote.warnings.iter().map(ToString::to_string).collect()
}

pub(crate) fn refused<T: core::fmt::Debug>(
    answer: Result<T, Halt<MovementError>>,
) -> MovementError {
    match answer {
        Err(Halt::Module(error)) => error,
        other => panic!("{other:?}"),
    }
}

// Verifies: MOV-001 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_quote_through_the_interface_tells_all_or_the_first_refusal() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let first = quoted(&world, &alice, ("p2p_transfer", wallet(&bob)), 10_000, None).await;
    let first = first.unwrap();
    let units: Vec<_> = first
        .charges
        .iter()
        .map(|one| one.amount.minor_units())
        .collect();
    assert_eq!(units, [500, 75]);
    assert_eq!(
        (first.total, first.received),
        (money(10_575), money(10_000))
    );
    assert_eq!((first.route.clone(), first.executes_on), (None, None));
    assert_eq!(first.arrives_from, first.arrives_to);
    assert_eq!(warned(&first), ["new_payee"]);
    let wire = first.write();
    for member in [
        "charges",
        "total",
        "received",
        "arrivesFrom",
        "arrivesTo",
        "approvalLevel",
        "warnings",
        "expiresAt",
    ] {
        assert!(!wire[member].is_null(), "{member}: {wire}");
    }
    // The same way back: nothing is lost on the wire.
    assert_eq!(MovementQuote::read(wire.clone()).unwrap(), first);

    world.pay(&alice, bob.wallet, 10_000).await;
    *world.outside.hint.lock().unwrap() = Some("new_device".to_owned());
    let again = quoted(&world, &alice, ("p2p_transfer", wallet(&bob)), 10_000, None).await;
    assert_eq!(
        warned(&again.unwrap()),
        ["possible_duplicate", "risk_hint_new_device"]
    );
    *world.outside.hint.lock().unwrap() = None;

    // Outside: the way that would be taken, and the arrival on the day of execution.
    let to = world.payee(&alice);
    let outside = || endpoint(MovementEndpointKind::ExternalAccount, &to.to_string());
    let sent = |units| {
        quoted(
            &world,
            &alice,
            ("bank_transfer_out", outside()),
            units,
            None,
        )
    };
    let today = sent(1_000).await.unwrap();
    assert_eq!(today.route, Some(code(BANK)));
    assert_eq!(today.arrives_to.to_string(), "2026-03-10T09:00:10.000Z");
    world.outside.calendar.store(1, Ordering::SeqCst);
    let later = sent(2_000).await.unwrap();
    assert_eq!(later.executes_on.unwrap().to_string(), "2026-03-11");
    assert_eq!(later.arrives_from.to_string(), "2026-03-11T00:00:00.000Z");
    assert_eq!(warned(&later), ["new_payee", "next_business_day"]);
    world.outside.calendar.store(0, Ordering::SeqCst);
    world.outside.sea.rules.lock().unwrap().routes = vec![route(BANK, 5, false)];
    assert_eq!(
        refused(sent(1_000).await),
        MovementError::NetworkUnavailable
    );
    // The type is off and the source is not theirs: the first of the two is told.
    let free_text = quoted(
        &world,
        &alice,
        ("p2p_transfer", wallet(&bob)),
        1_000,
        Some("Abebe"),
    );
    assert!(free_text.await.is_err());
    world.outside.rules.lock().unwrap().remove("p2p_transfer");
    let off = quoted(&world, &bob, ("p2p_transfer", wallet(&alice)), 1, None).await;
    assert_eq!(refused(off), MovementError::TypeNotAvailable);
    assert_eq!(world.count("movement.movement"), "1");
}

/// Breaks one after the other what the checks look at, in the order of MOV-013.
fn broken(world: &World, bob: &Person, from: usize) {
    let mut rules_now = world.outside.rules.lock().unwrap();
    if from <= 3 {
        let [strict, _] = rules(500, 10_000);
        rules_now.insert("p2p_transfer", strict);
    }
    if from == 0 {
        rules_now.remove("p2p_transfer");
    }
    drop(rules_now);
    let mut wallets = world.outside.wallets.lock().unwrap();
    if from <= 2 {
        "Somebody else".clone_into(&mut wallets.get_mut(&bob.wallet.to_bytes()).unwrap().name);
    }
    if from <= 1 {
        wallets.remove(&bob.wallet.to_bytes());
    }
    drop(wallets);
    if from <= 4 {
        world.outside.screen.store(1, Ordering::SeqCst);
    }
}

// Verifies: MOV-013 (I).
#[tokio::test(flavor = "multi_thread")]
async fn of_everything_that_is_wrong_the_first_in_order_is_the_reason() {
    let world = World::new().await;
    let mut reasons = Vec::new();
    for from in 0..=5 {
        world.outside.screen.store(0, Ordering::SeqCst);
        let [free, _] = rules(500, 100_000_000);
        world
            .outside
            .rules
            .lock()
            .unwrap()
            .insert("p2p_transfer", free);
        let (alice, bob) = (world.person(100_000).await, world.person(0).await);
        let quote = world.quote(&alice, bob.wallet, 50_000).await.unwrap();
        // Of the money too little is left, whatever else is wrong.
        let carol = world.person(0).await;
        world.pay(&alice, carol.wallet, 60_000).await;
        let screened = world.outside.screened.load(Ordering::SeqCst);
        broken(&world, &bob, from);
        let of_key = key(world.next());
        let done = world.submit(&alice, &quote, of_key, true).await.unwrap();
        assert_eq!(done.state, MovementState::Refused, "{from}");
        // Nothing after the first refusal is asked.
        let after = world.outside.screened.load(Ordering::SeqCst);
        assert_eq!(after - screened, u32::from(from >= 4), "{from}");
        assert_eq!(world.available(alice.wallet).await, 39_425);
        reasons.push(done.reason.unwrap().to_string());
    }
    let named = |error: MovementError| kit_contract::registry::code(&error).to_string();
    assert_eq!(reasons[0], named(MovementError::TypeNotAvailable));
    assert_eq!(reasons[1], named(MovementError::DestinationNotUsable));
    assert_eq!(reasons[2], named(MovementError::ApprovalInvalid));
    assert!(reasons[3].starts_with("WLT-12"), "{reasons:?}");
    let mut all = reasons.clone();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), 6, "{reasons:?}");
}

/// One movement and what its hold and the instructions say of it.
fn held(world: &World, of: &Movement) -> (String, usize) {
    let id = uuid(of.movement_id);
    let hold = format!("SELECT state FROM ledger.hold WHERE movement_id = '{id}'");
    let sent = world.outside.sea.sent.lock().unwrap();
    let left = sent.iter().filter(|one| one.0 == of.movement_id).count();
    (world.db.ask(&hold).trim().to_owned(), left)
}

// Verifies: MOV-023 (F).
// Example: MOV-023/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_network_that_never_answers_leaves_the_payment_pending_and_reserved() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sent = world.send_out(&alice, 10_000).await;
    assert_eq!(sent.state, MovementState::Pending);
    assert_eq!(sent.outcome, MovementOutcome::Unknown);
    assert!(sent.deadline_at.is_some(), "the time that the person sees");
    // Now a cheaper way opens and the first one closes: it is not taken for this payment.
    world.outside.sea.rules.lock().unwrap().routes =
        vec![route("bank-9", 1, true), route(BANK, 5, false)];
    for minute in 1..=30 {
        world.at(&format!("2026-03-10T09:{minute:02}:00.000Z"));
        world.work().await;
        assert_eq!(world.state_of(&sent), "pending", "{minute}");
        assert_eq!(held(&world, &sent), ("active".to_owned(), 1), "{minute}");
    }
    assert_eq!(world.available(alice.wallet).await, 100_000 - 10_575);
}

// Verifies: MOV-024 (F).
// Example: MOV-024/a (F).
#[tokio::test(flavor = "multi_thread")]
async fn the_third_enquiry_completes_once_wherever_the_program_stops() {
    let world = World::new().await;
    let alice = world.person(10_000_000).await;
    let mut stopped = 0;
    for nth in 0..12 {
        world.at("2026-03-10T09:00:00.000Z");
        let sent = world.send_out(&alice, 1_000).await;
        let asks = || world.outside.sea.ask_says.lock().unwrap();
        // Two enquiries are lost, the third is answered, and the program stops at some step.
        asks().extend([Say::Silence, Say::Silence, Say::Is(Class::Done)]);
        for (second, left) in [("05", 2), ("25", 1)] {
            world.at(&format!("2026-03-10T09:00:{second}.000Z"));
            world.work().await;
            assert_eq!(asks().len(), left, "an enquiry after each interval");
            assert_eq!(world.state_of(&sent), "pending");
        }
        world.at("2026-03-10T09:02:00.000Z");
        world.engine.stop_at(nth);
        let mut context = world.context();
        let run = world.engine.resume(&mut context, i64::MAX / 2, 50).await;
        world.engine.stop_at(0);
        stopped += i32::from(run.is_err());
        // Asked again after a stop, the bank says the same.
        world.at("2026-03-10T09:10:00.000Z");
        asks().push_back(Say::Is(Class::Done));
        world.work().await;
        world.work().await;
        asks().clear();
        assert_eq!(world.state_of(&sent), "completed", "{nth}");
        assert_eq!(held(&world, &sent), ("captured".to_owned(), 1), "{nth}");
        let id = uuid(sent.movement_id);
        let journals = format!("SELECT count(*) FROM ledger.journal WHERE movement_id = '{id}'");
        assert_eq!(world.number(&journals), 1, "{nth}");
        let told = format!(
            "SELECT count(*) FROM movement.kit_outbox WHERE kind = 'movement.completed.v1' \
             AND subject = '{}'",
            sent.movement_id
        );
        assert_eq!(world.number(&told), 1, "{nth}");
    }
    assert!(stopped >= 3, "{stopped}");
    assert_eq!(world.available(alice.wallet).await, 10_000_000 - 12 * 1_575);
}

// Verifies: MOV-028 (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_chosen_route_and_its_reason_are_stored_and_stay() {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    let mut small = route("small", 1, true);
    small.amounts = (1, 5_000);
    let two = vec![route("dear", 9, true), route(BANK, 5, true), small];
    world.outside.sea.rules.lock().unwrap().routes = two;
    let stored = |of: &Movement| {
        let id = uuid(of.movement_id);
        let asked = format!(
            "SELECT connector || ' ' || route_reason FROM movement.sent WHERE movement_id = '{id}'"
        );
        world.db.ask(&asked).trim().to_owned()
    };
    let first = world.send_out(&alice, 5_000).await;
    assert_eq!(stored(&first), "small cost_then_speed");
    assert_eq!(first.route, Some(code("small")));
    let second = world.send_out(&alice, 5_001).await;
    assert_eq!(stored(&second), format!("{BANK} cost_then_speed"));
    world.outside.sea.rules.lock().unwrap().routes = vec![route("dear", 9, true)];
    let third = world.send_out(&alice, 5_001).await;
    assert_eq!(stored(&third), "dear only_route");
    // Other rules later do not rewrite the choice, nor does anybody else.
    assert_eq!(stored(&second), format!("{BANK} cost_then_speed"));
    let change = "UPDATE movement.sent SET route_reason = 'only_route'";
    assert!(world.db.psql("movement", &[change]).is_err());
}

// Verifies: MOV-073 (I).
#[tokio::test(flavor = "multi_thread")]
async fn an_institution_restricts_and_raises_a_type_and_its_postings_stay() {
    let world = World::new().await;
    let (alice, bob) = (world.person(1_000_000).await, world.person(0).await);
    let posted = |of: &Movement| {
        let id = uuid(of.movement_id);
        world.db.ask(&format!(
            "SELECT string_agg(a.code || e.side || e.amount, ' ' ORDER BY a.code, e.side) \
             FROM ledger.line AS e JOIN ledger.journal AS j ON j.id = e.journal_id \
             JOIN ledger.account AS a ON a.id = e.account_id WHERE j.movement_id = '{id}'"
        ))
    };
    let before = posted(&world.pay(&alice, bob.wallet, 1_000).await);
    let ask = || quoted(&world, &alice, ("p2p_transfer", wallet(&bob)), 1_000, None);
    let mut bars = [Barred::default(), Barred::default(), Barred::default()];
    bars[0].roles.push("customer".to_owned());
    bars[1].channels.push("app".to_owned());
    bars[2].endpoints.push(MovementEndpointKind::Wallet);
    for barred in bars {
        *world.outside.barred.lock().unwrap() = barred;
        assert_eq!(refused(ask().await), MovementError::TypeNotAvailable);
    }
    // What is barred for others is open for this person.
    *world.outside.barred.lock().unwrap() = Barred {
        roles: vec!["transfers".to_owned()],
        channels: vec!["ussd".to_owned()],
        endpoints: vec![MovementEndpointKind::ExternalAccount],
    };
    *world.outside.approval.lock().unwrap() = vec![ApprovalRule {
        from: Some(money(1_000)),
        known_payee: None,
        channel: None,
        risk_hint: None,
        level: "approve+".to_owned(),
    }];
    let raised = ask().await.unwrap();
    let plus = movement::MovementApprovalLevel::ApprovePlus;
    assert_eq!(raised.approval_level, plus);
    world.outside.approval.lock().unwrap().clear();
    assert_eq!(posted(&world.pay(&alice, bob.wallet, 1_000).await), before);
    let off = world.outside.rules.lock().unwrap().remove("p2p_transfer");
    assert!(off.is_some());
    assert_eq!(refused(ask().await), MovementError::TypeNotAvailable);
}

/// `movement.Get` of this person.
pub(crate) async fn get(
    world: &World,
    who: &Person,
    of: &Movement,
) -> Result<movement::GetResponse, Refusal<MovementError>> {
    let call = world
        .admitted::<op::Get>(who, None, key(world.next()))
        .unwrap();
    let request = movement::GetRequest {
        movement_id: of.movement_id,
    };
    MovementApi::get(&world.engine, &mut world.context(), &call, request).await
}

// Verifies: MOV-090 (C).
#[tokio::test(flavor = "multi_thread")]
async fn the_answer_has_every_part_for_the_sender_and_none_of_theirs_for_the_receiver() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let paid = world.pay(&alice, bob.wallet, 10_000).await;
    let sender = get(&world, &alice, &paid).await.unwrap().write();
    let receiver = get(&world, &bob, &paid).await.unwrap().write();
    let (own, theirs) = (
        &sender["details"]["movement"],
        &receiver["details"]["movement"],
    );
    assert_eq!(own["state"], "MOVEMENT_STATE_COMPLETED");
    assert_eq!(own["total"]["minorUnits"], "10575");
    assert_eq!(own["charges"].as_array().unwrap().len(), 2);
    assert_eq!(sender["details"]["history"].as_array().unwrap().len(), 4);
    // Whatever the receiver reads, the charges and the total of the sender are not in it.
    let text = receiver.to_string();
    for hidden in ["10575", "\"500\"", "\"75\"", &alice.device.to_string()] {
        assert!(sender.to_string().contains(hidden), "{hidden}: {sender}");
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
    assert_eq!(theirs["amount"]["minorUnits"], "10000");
    // A refused one has its reason, and one on its way the expected time.
    world.outside.screen.store(1, Ordering::SeqCst);
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    let stopped = world.submit(&alice, &quote, key(world.next()), true).await;
    world.outside.screen.store(0, Ordering::SeqCst);
    let stopped = get(&world, &alice, &stopped.unwrap())
        .await
        .unwrap()
        .write();
    let reason = stopped["details"]["movement"]["reason"].to_string();
    assert!(reason.contains("WLT-"), "{stopped}");
    let away = world.send_out(&alice, 1_000).await;
    let away = get(&world, &alice, &away).await.unwrap().write();
    let away = &away["details"]["movement"];
    assert_eq!(away["outcome"], "MOVEMENT_OUTCOME_UNKNOWN");
    assert!(!away["deadlineAt"].is_null(), "{away}");
}
