// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks on what a company confirms: too few persons, the same one twice, other content, other
//! modules, races, and the database addressed directly.

use kit_contract::{Module, PersonalText, Strength};
use kit_errors::GeneralError;
use kit_ids::{Instant, MandateId};
use movement::{
    Fault, MovementContainer, MovementDecision, MovementError, MovementEvidence,
    MovementMandateState, MovementState, SubmitContainerRequest, op,
};

use crate::companies::{
    File, Firm, UNTIL, Wanted, decide, evidence, file, firm, mandate_content, put, run, seen, sha,
    sign, signed, submit, sums,
};
use crate::mandates::{module, not_valid};
use crate::reversal::by_hand;
use crate::world::{Person, World, code, money};

fn invalid<T: core::fmt::Debug>(answer: &Result<T, Fault>) -> bool {
    matches!(answer, Err(Fault::Refused(MovementError::ApprovalInvalid)))
}

fn field(answer: &Result<MovementContainer, Fault>) -> bool {
    matches!(
        answer,
        Err(Fault::General(GeneralError::InvalidRequest { .. }))
    )
}

/// The confirmation of a payment file by this user.
fn by(world: &World, user: &Person, content: &str) -> MovementEvidence {
    sign(world, user, "payment_file", content, Strength::ApprovePlus)
}

/// One change of a request.
type Change = Box<dyn Fn(&mut SubmitContainerRequest)>;

fn with(file: &File, evidence: Vec<MovementEvidence>) -> SubmitContainerRequest {
    let mut request = file.request.clone();
    request.evidence = evidence;
    request
}

// Verifies: MOV-080 (S).
#[tokio::test(flavor = "multi_thread")]
async fn too_few_persons_and_other_content_keep_no_container() {
    let world = World::new().await;
    let firm = firm(&world, 100_000).await;
    let [one, two, _] = &firm.users[..] else {
        panic!("three users")
    };
    let to = world.person(0).await;
    let stranger = world.person(0).await;
    let file = file(&world, &firm, &[(&to, 1_000), (&to, 2_000)]);
    let text = file.content.as_str();
    let pair = || vec![by(&world, one, text), by(&world, two, text)];
    // Nobody, one person where two are needed, one person twice, and one of another company.
    assert!(submit(&world, with(&file, Vec::new())).await.is_err());
    let cases = [
        vec![by(&world, one, text)],
        vec![by(&world, one, text), by(&world, one, text)],
        vec![by(&world, one, text), by(&world, &stranger, text)],
    ];
    for case in cases {
        assert!(invalid(&submit(&world, with(&file, case)).await));
    }
    // One phone that signs for two persons, under the same name of the key and under two.
    let mut same = pair();
    same[1].key = same[0].key.clone();
    assert!(invalid(&submit(&world, with(&file, same)).await));
    let same = pair();
    {
        let mut kept = world.outside.signed.lock().unwrap();
        let first = kept[same[0].key.as_ref().unwrap().as_str()].thumb.clone();
        let second = same[1].key.as_ref().unwrap().as_str();
        kept.get_mut(second).unwrap().thumb = first;
    }
    assert!(invalid(&submit(&world, with(&file, same)).await));
    // Another act, a weaker confirmation, other content, and a key that nobody has.
    let approve = Strength::Approve;
    let plus = Strength::ApprovePlus;
    for (act, content, strength) in [
        ("payment", text.to_owned(), plus),
        ("payment_file", text.to_owned(), approve),
        ("payment_file", text.replace("30.00 ETB", "29.00 ETB"), plus),
    ] {
        let mut case = vec![by(&world, one, text)];
        case.push(sign(&world, two, act, &content, strength));
        assert!(submit(&world, with(&file, case)).await.is_err(), "{act}");
    }
    let case = vec![
        by(&world, one, text),
        evidence("payment_file", "suppliers march", "nobody"),
    ];
    assert!(submit(&world, with(&file, case)).await.is_err());
    for table in [
        "container",
        "container_order",
        "company_approval",
        "movement",
    ] {
        let kept = world.count(&format!("movement.{table}"));
        assert_eq!(kept, "0", "{table}");
    }
    // The same file with two persons is taken.
    submit(&world, with(&file, pair())).await.unwrap();
}

/// A confirmation whose time has ended, with everything else right.
async fn late(world: &World, firm: &Firm, file: &File) {
    let past = "2026-03-10T08:00:00.000Z";
    let mut late = file.clone();
    late.content = file.content.replace(UNTIL, past);
    let mut late = signed(world, late, &[&firm.users[0], &firm.users[1]]);
    for evidence in &mut late.evidence {
        evidence.content.until = Instant::parse(past).unwrap();
    }
    assert!(invalid(&submit(world, late).await));
}

// Verifies: MOV-080 (S). Example: MOV-080/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn nothing_in_a_confirmed_file_can_be_changed_afterwards() {
    let world = World::new().await;
    let firm = firm(&world, 100_000).await;
    let to = [world.person(0).await, world.person(0).await];
    let file = file(&world, &firm, &[(&to[0], 1_000), (&to[1], 2_000)]);
    let good = signed(&world, file.clone(), &[&firm.users[0], &firm.users[1]]);
    let other = crate::mandates::endpoint(&to[1]);
    let wallet = crate::mandates::endpoint(&to[0]);
    let hash = sha(&world, "another root");
    let changes: Vec<(&str, Change)> = vec![
        (
            "receiver",
            Box::new(move |file| file.items[0].destination = other.clone()),
        ),
        (
            "amounts",
            Box::new(|file| {
                file.items[0].amount = money(2_000);
                file.items[1].amount = money(1_000);
            }),
        ),
        (
            "name",
            Box::new(|file| {
                file.items[0].to_name = PersonalText::new("Somebody Else".to_owned());
            }),
        ),
        (
            "salt",
            Box::new(|file| file.items[0].salt = file.items[1].salt.clone()),
        ),
        ("root", Box::new(move |file| file.root = hash.clone())),
    ];
    for (what, change) in changes {
        let mut request = good.clone();
        change(&mut request);
        let answer = submit(&world, request).await;
        assert!(invalid(&answer), "{what}: {answer:?}");
    }
    let forms: Vec<(&str, Change)> = vec![
        ("total", Box::new(|file| file.total = money(3_001))),
        ("number", Box::new(|file| file.items[1].number = 3)),
        ("order", Box::new(|file| file.items.swap(0, 1))),
        (
            "type",
            Box::new(|file| file.items[0].movement_type = code("refund")),
        ),
        (
            "a container",
            Box::new(|file| file.items[0].movement_type = code("bulk_payment")),
        ),
        ("nothing", Box::new(|file| file.items.clear())),
        ("source", Box::new(move |file| file.source = wallet.clone())),
        (
            "zero",
            Box::new(|file| {
                file.items[0].amount = money(0);
                file.total = money(2_000);
            }),
        ),
    ];
    for (what, change) in forms {
        let mut request = good.clone();
        change(&mut request);
        assert!(submit(&world, request).await.is_err(), "{what}");
    }
    let mut request = good.clone();
    request.items[1].number = 3;
    assert!(field(&submit(&world, request).await));
    late(&world, &firm, &file).await;
    // Only `business` submits, and nobody else pays a container with a quote.
    let admitted = module::<op::SubmitContainer>(&world, Module::Transfers, None);
    let engine = &world.engine;
    let mut ctx = world.context();
    let answer = engine
        .submit_container(&mut ctx, &admitted, good.clone())
        .await;
    let refused = MovementError::TypeNotAvailable;
    assert!(matches!(answer, Err(Fault::Refused(error)) if error == refused));
    assert_eq!(world.count("movement.container"), "0");
    // The same ID with another file is told apart from a repeat.
    submit(&world, good.clone()).await.unwrap();
    let mut other = crate::companies::file(&world, &firm, &[(&to[0], 500)]);
    let (new, old) = (other.request.container_id, good.container_id);
    other.request.container_id = old;
    other.content = other.content.replace(&new.to_string(), &old.to_string());
    let other = signed(&world, other, &[&firm.users[0], &firm.users[1]]);
    let answer = submit(&world, other).await;
    assert!(
        matches!(answer, Err(Fault::General(GeneralError::KeyReused))),
        "{answer:?}"
    );
}

// Verifies: MOV-081, MOV-063 (S, F).
#[tokio::test(flavor = "multi_thread")]
async fn many_runs_and_a_stop_at_once_pay_each_item_at_most_once() {
    let world = World::new().await;
    let firm = firm(&world, 1_000_000).await;
    let to = world.person(0).await;
    let lines: Vec<_> = (0..12).map(|_| (&to, 1_000)).collect();
    let file = file(&world, &firm, &lines);
    let request = signed(&world, file, &[&firm.users[0], &firm.users[1]]);
    let id = request.container_id;
    // Two instances take over the same request at once.
    let (first, second) = tokio::join!(
        submit(&world, request.clone()),
        submit(&world, request.clone())
    );
    let container = first.or(second).unwrap();
    submit(&world, request).await.unwrap();
    let cancel = async {
        let request = movement::CancelRequest {
            movement_id: container.movement_id,
            reason_code: None,
            stop_id: None,
        };
        let admitted =
            crate::companies::acting::<op::Cancel>(&world, &firm.company, &firm.users[2]);
        let mut ctx = world.context();
        tokio::time::sleep(core::time::Duration::from_millis(60)).await;
        world.engine.cancel(&mut ctx, &admitted, request).await
    };
    let work = async || {
        let mut ctx = world.context();
        // An item that another instance has taken is a conflict for this one, never a payment.
        drop(world.engine.resume(&mut ctx, i64::MAX / 2, 10).await);
    };
    let ((), (), (), stopped) = tokio::join!(work(), work(), work(), cancel);
    stopped.unwrap();
    run(&world).await;
    run(&world).await;
    let now = seen(&world, id).await.container;
    let paid: i64 = sums(&now)
        .iter()
        .filter(|sum| sum.0 == MovementState::Completed)
        .map(|sum| sum.2)
        .sum();
    let ended: u32 = sums(&now)
        .iter()
        .filter(|sum| matches!(sum.0, MovementState::Completed | MovementState::Cancelled))
        .map(|sum| sum.1)
        .sum();
    assert_eq!(ended, 12, "{:?}", now.items);
    assert_eq!(world.available(to.wallet).await, paid);
    world.consistent();
}

// Verifies: MOV-080, MOV-081 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_database_itself_pays_no_item_that_was_not_confirmed() {
    let world = World::new().await;
    let firm = firm(&world, 100_000).await;
    let to = world.person(0).await;
    let file = file(&world, &firm, &[(&to, 1_000), (&to, 1_000)]);
    let id = file.request.container_id;
    let text = file.content.clone();
    let request = signed(&world, file, &[&firm.users[0], &firm.users[1]]);
    submit(&world, request).await.unwrap();
    let uuid = |table: &str, column: &str| {
        let asked = format!("SELECT {column} FROM movement.{table} LIMIT 1");
        world.db.ask(&asked).trim().to_owned()
    };
    let container = uuid("container_order", "container_id");
    let hash = sha(&world, &text);
    let party = &firm.users[2].party;
    let refused = [
        // An item taken without its movement, changed, added, or put back.
        format!("SELECT movement.begin_item('{container}', 1)"),
        format!("UPDATE movement.item_plan SET destination = '{container}'"),
        "UPDATE movement.container_item SET state = 'waiting' WHERE n = 1".to_owned(),
        "DELETE FROM movement.item_plan".to_owned(),
        format!(
            "INSERT INTO movement.item_run (container_id, n, movement_id) VALUES \
             ('{container}', 1, '{container}')"
        ),
        // A person who joins later, and an order that is opened again.
        format!(
            "SELECT movement.put_approvals(NULL, '{container}', ARRAY['{container}'::uuid], \
             ARRAY['{party}'], ARRAY['{}'], decode('{}', 'hex'))",
            hash.as_str(),
            hash.as_str()
        ),
        "UPDATE movement.container_order SET closed_ms = NULL".to_owned(),
        "UPDATE movement.company_approval SET party = 'x'".to_owned(),
    ];
    for statement in &refused {
        let answer = by_hand(&world, true, &[statement]);
        assert!(answer.is_err(), "{statement}: {answer:?}");
    }
    run(&world).await;
    run(&world).await;
    let now = seen(&world, id).await.container;
    assert_eq!(sums(&now), [(MovementState::Completed, 2, 2_000)]);
    // A finished one is neither taken again nor stopped.
    let again = format!("SELECT movement.begin_item('{container}', 1)");
    drop(by_hand(&world, true, &[&again]));
    run(&world).await;
    assert_eq!(world.available(to.wallet).await, 2_000);
    world.consistent();
}

// Verifies: MOV-080, MOV-081 (S, I). Example: MOV-080/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn one_receiver_changed_behind_the_root_is_refused_and_all_others_are_paid() {
    let world = World::new().await;
    let firm = firm(&world, 1_000_000).await;
    let to = [world.person(0).await, world.person(0).await];
    let lines: Vec<_> = (0..20).map(|at| (&to[at % 2], 1_000)).collect();
    let file = file(&world, &firm, &lines);
    let id = file.request.container_id;
    let request = signed(&world, file, &[&firm.users[0], &firm.users[1]]);
    submit(&world, request).await.unwrap();
    // Only the owner of the database can do this at all, past its own guards.
    let of = |at: usize| world.wallet_number(to[at].wallet);
    let (from, into) = (of(0), of(1));
    let change = format!(
        "UPDATE movement.container_item SET leaf = convert_to(replace(convert_from(leaf, 'UTF8'), \
         '{from}', '{into}'), 'UTF8') WHERE n = 7"
    );
    by_hand(&world, false, &[&change]).unwrap();
    run(&world).await;
    run(&world).await;
    let now = seen(&world, id).await;
    let line = &now.lines[6];
    assert_eq!(line.state, MovementState::Refused);
    assert_eq!(line.reason, Some(code("WLT-1114")));
    assert_eq!(
        sums(&now.container),
        [
            (MovementState::Completed, 19, 19_000),
            (MovementState::Refused, 1, 1_000)
        ]
    );
    assert_eq!(world.available(to[0].wallet).await, 9_000);
    assert_eq!(world.available(to[1].wallet).await, 10_000);
    world.consistent();
}

async fn waiting(world: &World, firm: &Firm, to: &Person, others: u32) -> (MandateId, String) {
    let id = MandateId::new(&*world.clock, &*world.random);
    let wanted = Wanted {
        id,
        to,
        others: Some((others, "business")),
        further: Vec::new(),
    };
    let mandate = put(world, firm, wanted).await.unwrap();
    assert_eq!(mandate.state, MovementMandateState::Waiting);
    (id, mandate_content(world, id, firm, to, 5_000))
}

// Verifies: MOV-054, MOV-056 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_company_mandate_never_works_with_too_few_or_wrong_persons() {
    let world = World::new().await;
    let firm = firm(&world, 100_000).await;
    let to = world.person(0).await;
    let stranger = world.person(0).await;
    let [first, second, third] = &firm.users[..] else {
        panic!("three users")
    };
    let wanted = |others, further| Wanted {
        id: MandateId::new(&*world.clock, &*world.random),
        to: &to,
        others,
        further,
    };
    // Without a rule one person alone is not enough, and only `business` sets one.
    let answer = put(&world, &firm, wanted(None, Vec::new())).await;
    assert!(invalid(&answer), "{answer:?}");
    for others in [(1, "transfers"), (0, "business"), (21, "business")] {
        let answer = put(&world, &firm, wanted(Some(others), Vec::new())).await;
        assert!(answer.is_err(), "{others:?}");
    }
    assert_eq!(world.count("movement.mandate"), "0");
    let (id, text) = waiting(&world, &firm, &to, 2).await;
    let approve = MovementDecision::Approve;
    let by = |user: &Person| sign(&world, user, "mandate", &text, Strength::Approve);
    let business = Module::Business;
    let cases = [
        // One where two are needed, the first again, one twice, a stranger, other content.
        vec![by(second)],
        vec![by(first), by(second)],
        vec![by(second), by(second)],
        vec![by(second), by(&stranger)],
        vec![
            by(second),
            sign(&world, third, "payment", &text, Strength::Approve),
        ],
    ];
    for case in cases {
        let answer = decide(&world, business, id, approve, case).await;
        assert!(invalid(&answer), "{answer:?}");
    }
    let wrong = sign(
        &world,
        third,
        "mandate",
        "something else",
        Strength::Approve,
    );
    let answer = decide(&world, business, id, approve, vec![by(second), wrong]).await;
    assert!(answer.is_err());
    for module in [Module::Transfers, Module::Trust] {
        // Refused before the engine is asked, or by it.
        if crate::mandates::may::<op::DecideApproval>(module) {
            let both = vec![by(second), by(third)];
            assert!(decide(&world, module, id, approve, both).await.is_err());
        }
    }
    assert!(world.outside.entered.lock().unwrap().is_empty());
    assert_eq!(world.count("movement.company_approval"), "1");
    // The module's own role cannot agree in its place.
    let uuid = world.db.ask("SELECT id FROM movement.mandate LIMIT 1");
    let uuid = uuid.trim();
    for statement in [
        format!(
            "SELECT movement.put_company('{uuid}', '{}', NULL, 0, 9)",
            first.party
        ),
        "UPDATE movement.mandate_company SET agreed_ms = 1".to_owned(),
        "UPDATE movement.mandate_company SET approvers = 0".to_owned(),
        "UPDATE movement.mandate SET state = 'active'".to_owned(),
    ] {
        drop(by_hand(&world, true, &[&statement]));
        let kept = "movement.mandate_company AS c JOIN movement.mandate AS d \
             ON d.id = c.mandate_id WHERE d.state = 'waiting' AND c.agreed_ms IS NULL \
             AND c.approvers = 2 AND c.rule IS NOT NULL";
        assert_eq!(world.count(kept), "1", "{statement}");
    }
    let agree = format!("SELECT movement.agree_mandate('{uuid}', 1)");
    let answer = by_hand(&world, true, &[&agree]).unwrap();
    assert!(answer.contains("missing"), "{answer}");
    // Declined, it never works; a decline is repeated without harm.
    for _ in 0..2 {
        let answer = decide(&world, business, id, MovementDecision::Decline, Vec::new()).await;
        assert_eq!(answer.unwrap().state, MovementMandateState::Ended);
    }
    let both = vec![by(second), by(third)];
    let answer = decide(&world, business, id, approve, both).await;
    assert!(not_valid(&answer), "{answer:?}");
}

// Verifies: MOV-056 (S, F).
#[tokio::test(flavor = "multi_thread")]
async fn of_a_yes_and_a_no_at_once_one_wins() {
    let world = World::new().await;
    let firm = firm(&world, 100_000).await;
    let to = world.person(0).await;
    for _ in 0..6 {
        let (id, text) = waiting(&world, &firm, &to, 1).await;
        let yes = sign(&world, &firm.users[1], "mandate", &text, Strength::Approve);
        let business = Module::Business;
        let (given, declined) = tokio::join!(
            decide(&world, business, id, MovementDecision::Approve, vec![yes]),
            decide(&world, business, id, MovementDecision::Decline, Vec::new()),
        );
        let state = crate::mandates::state_of(&world, id);
        match state.as_str() {
            "active" | "waiting" => assert!(declined.is_err(), "{declined:?}"),
            "ended" => assert!(given.is_err() && declined.is_ok(), "{given:?}"),
            other => panic!("{other}"),
        }
        let early = "movement.mandate_company AS c JOIN movement.mandate AS d \
             ON d.id = c.mandate_id WHERE d.state = 'active' AND c.agreed_ms IS NULL";
        assert_eq!(world.count(early), "0");
    }
}
