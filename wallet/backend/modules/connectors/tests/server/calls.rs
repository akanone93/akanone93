// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Storing, sending, repeating and the classes of answers, with money and with secrets.

use std::sync::Arc;

use connectors::{
    CallDirectRequest, ConnectorApi, ConnectorBuildContentResponse, ConnectorError,
    ConnectorModule, StoreCallRequest, op,
};
use kit_contract::testing::Ask;
use kit_contract::{
    Admitted, Base64, Caller, Code, Declared, Halt, Hash, Module, PersonalText, Refusal, UuidText,
};
use kit_db::Cause;
use kit_flow::{Boundaries, Boundary, Watch};
use kit_ids::SeededRandom;
use tokio::task::JoinSet;

use crate::signer::{Payment, STRANGER};
use crate::sim::Mode;
use crate::world::{START, World};

pub(crate) const BODY: &str = "{\"reference\":\"100200\"}";

pub(crate) fn admitted<O: Declared>(module: Module) -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, Caller::System)
        .unwrap()
        .from_module(module);
    crate::world::fresh(&ask)
}

pub(crate) fn key(n: u8) -> String {
    format!("00000000-0000-4000-9000-0000000000{n:02}")
}

pub(crate) fn base64(text: &str) -> String {
    bytes_base64(text.as_bytes())
}

pub(crate) fn bytes_base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut all = 0_u32;
        for place in 0..3 {
            all = all << 8 | u32::from(chunk.get(place).copied().unwrap_or(0));
        }
        for place in 0..4 {
            let sign = SIGNS[((all >> (18 - 6 * place)) & 63) as usize];
            out.push(if place <= chunk.len() {
                sign.into()
            } else {
                '='
            });
        }
    }
    out
}

pub(crate) fn payment(n: u8, key: &str) -> Payment<'_> {
    Payment {
        n,
        request_key: key,
        connector: "net-a",
        amount: 100_000,
        not_after: START + 3_600_000,
    }
}

/// What the owner builds for one payment.
pub(crate) fn built(statements: Option<(&str, &str)>) -> ConnectorBuildContentResponse {
    let wrap = |text: &str| Base64::parse(&base64(text)).unwrap();
    ConnectorBuildContentResponse {
        no_longer_wanted: false,
        content_parts: vec![PersonalText::new(BODY.to_owned())],
        instruction: statements.map(|s| wrap(s.0)),
        permit: statements.map(|s| wrap(s.1)),
    }
}

pub(crate) fn stored(world: &World, payment: &Payment<'_>, content: &str) -> StoreCallRequest {
    StoreCallRequest {
        connector_id: Code::parse(payment.connector).unwrap(),
        operation: Code::parse("SendPayment").unwrap(),
        request_key: UuidText::parse(payment.request_key).unwrap(),
        content_hash: Hash::parse(&world.module.content_hash([content].into_iter())).unwrap(),
        purpose: None,
        owner_ref: None,
        movement_id: Some(payment.movement().parse().unwrap()),
        subject: None,
        consent_id: None,
        send_before: kit_ids::Instant::from_unix_millis(payment.not_after).unwrap(),
        target_ref: None,
    }
}

pub(crate) async fn store(
    world: &World,
    module: Module,
    request: StoreCallRequest,
) -> Result<String, Refusal<ConnectorError>> {
    let admitted = admitted::<op::StoreCall>(module);
    let mut ctx = world.context();
    let done = ctx.transaction_boxed(Cause::operation("connector.StoreCall"), |tx| {
        let (admitted, request, module) = (&admitted, request.clone(), &world.module);
        Box::pin(
            async move { Ok::<_, kit_db::DbError>(module.store_call(tx, admitted, request).await) },
        )
    });
    done.await
        .unwrap()
        .map(|answer| answer.call.id.as_str().to_owned())
}

/// Stores payment `n` with what its owner will build for it.
pub(crate) async fn pay(world: &World, n: u8) -> String {
    let key = key(n);
    let payment = payment(n, &key);
    let (instruction, permit) = payment.statements();
    let content = built(Some((&instruction, &permit)));
    world
        .around
        .book
        .built
        .lock()
        .unwrap()
        .push((key.clone(), content));
    store(world, Module::Movement, stored(world, &payment, BODY))
        .await
        .unwrap()
}

pub(crate) async fn round(world: &World) {
    let mut ctx = world.context();
    let mut running = world.module.send_due(&mut ctx, 100).await.unwrap();
    while running.join_next().await.is_some() {}
}

pub(crate) fn state(world: &World, id: &str) -> String {
    world.db.ask(&format!(
        "SELECT state || ' ' || coalesce(detail, '-') || ' ' || coalesce(reason, '-') \
         FROM connector.call WHERE id = '{id}'"
    ))
}

async fn ready() -> World {
    let world = World::new().await;
    world.open("net-a").await;
    world
}

// Verifies: CNX-010, CNX-011, CNX-023.
// Example: CNX-011/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_handed_over_twice_is_paid_once() {
    let world = ready().await;
    let id = pay(&world, 1).await;
    assert_eq!(
        world.around.sim.payments(),
        0,
        "nothing leaves while it is stored"
    );
    tokio::join!(round(&world), round(&world));
    assert_eq!(state(&world, &id), "done - -");
    let first_key = key(1);
    let again = stored(&world, &payment(1, &first_key), BODY);
    assert_eq!(store(&world, Module::Movement, again).await.unwrap(), id);
    round(&world).await;
    assert_eq!(world.around.sim.received.lock().unwrap().len(), 1);
    assert_eq!(world.around.sim.payments(), 1);
    let other = stored(&world, &payment(1, &first_key), "{\"reference\":\"200\"}");
    let refused = store(&world, Module::Movement, other).await.unwrap_err();
    assert!(format!("{refused:?}").contains("KEY_REUSED"), "{refused:?}");
    // The same movement under another key would be a second payment.
    let second_key = key(2);
    let second = stored(
        &world,
        &Payment {
            request_key: &second_key,
            ..payment(1, &first_key)
        },
        BODY,
    );
    let refused = store(&world, Module::Movement, second).await.unwrap_err();
    assert!(
        format!("{refused:?}").contains("ILLEGAL_STATE"),
        "{refused:?}"
    );
    // Money is ordered by the engine only.
    let third_key = key(3);
    let third = stored(&world, &payment(3, &third_key), BODY);
    let refused = store(&world, Module::Payments, third).await.unwrap_err();
    assert!(
        format!("{refused:?}").contains("NOT_ALLOWED"),
        "{refused:?}"
    );
}

// Verifies: CNX-022.
#[tokio::test(flavor = "multi_thread")]
async fn a_missing_old_used_or_foreign_permit_lets_nothing_leave() {
    let world = ready().await;
    let used = pay(&world, 1).await;
    round(&world).await;
    assert_eq!(state(&world, &used), "done - -");
    let (first_key, fourth_key, fifth_key, sixth_key) = (key(1), key(4), key(5), key(6));
    let spent = payment(1, &first_key).statements();
    let forged = {
        let (instruction, _) = payment(4, &fourth_key).statements();
        let permit = payment(4, &fourth_key).signed_permit(STRANGER, &instruction);
        (instruction, permit)
    };
    let old = Payment {
        not_after: START - 1,
        ..payment(5, &fifth_key)
    }
    .statements();
    let large = Payment {
        amount: 6_000_000,
        ..payment(6, &sixth_key)
    };
    let cases = [
        (2, None, "not_executed permit_invalid WLT-1607"),
        (3, Some(spent), "not_executed permit_invalid WLT-1607"),
        (4, Some(forged), "not_executed permit_invalid WLT-1607"),
        (5, Some(old), "not_executed permit_invalid WLT-1607"),
        (6, Some(large.statements()), "not_executed - WLT-1603"),
    ];
    for (n, statements, wanted) in cases {
        let request_key = key(n);
        let order = if n == 6 {
            large_of(&request_key)
        } else {
            payment(n, &request_key)
        };
        let content = built(statements.as_ref().map(|s| (s.0.as_str(), s.1.as_str())));
        world
            .around
            .book
            .built
            .lock()
            .unwrap()
            .push((request_key.clone(), content));
        let request = stored(&world, &order, BODY);
        let id = store(&world, Module::Movement, request).await.unwrap();
        round(&world).await;
        assert_eq!(state(&world, &id), wanted, "payment {n}");
    }
    assert_eq!(world.around.sim.received.lock().unwrap().len(), 1);
    assert_eq!(world.around.alarms.lock().unwrap().len(), 4);
}

fn large_of(key: &str) -> Payment<'_> {
    Payment {
        amount: 6_000_000,
        ..payment(6, key)
    }
}

// Verifies: CNX-013, CNX-014, CNX-023, CNX-024.
#[tokio::test(flavor = "multi_thread")]
async fn an_unclear_or_foreign_answer_leaves_the_payment_unknown_and_unsent() {
    let world = ready().await;
    let cases = [
        (1, Mode::Lost, "unknown connection_lost -"),
        (2, Mode::Huge, "unknown answer_unreadable -"),
        (3, Mode::OtherInstruction, "unknown answer_differs -"),
        (4, Mode::OtherReference, "unknown answer_differs -"),
        (5, Mode::NoStatement, "unknown answer_differs -"),
        (6, Mode::Silent, "unknown timeout -"),
    ];
    let mut ids = Vec::new();
    for (n, mode, wanted) in cases {
        world.around.sim.set(mode);
        let id = pay(&world, n).await;
        round(&world).await;
        assert_eq!(state(&world, &id), wanted, "{mode:?}");
        ids.push(id);
    }
    world.around.sim.set(Mode::Honest);
    for _ in 0..3 {
        world.advance(600_000);
        round(&world).await;
    }
    assert_eq!(world.around.sim.received.lock().unwrap().len(), ids.len());
}

// Verifies: CNX-030.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_after_the_time_limit_is_still_recorded_and_used() {
    let world = ready().await;
    world.around.sim.set(Mode::Slow(1200));
    let id = pay(&world, 1).await;
    round(&world).await;
    assert_eq!(state(&world, &id), "unknown timeout -");
    tokio::time::sleep(core::time::Duration::from_millis(900)).await;
    assert_eq!(state(&world, &id), "done - -");
    assert_eq!(world.around.sim.payments(), 1);
}

// Verifies: CNX-012, CNX-015, CNX-025.
#[tokio::test(flavor = "multi_thread")]
async fn money_is_sent_again_only_while_nothing_has_left() {
    let world = ready().await;
    world.around.sim.set(Mode::NotSent);
    let id = pay(&world, 1).await;
    round(&world).await;
    assert_eq!(state(&world, &id), "waiting connect_failed -");
    world.around.sim.set(Mode::Honest);
    world.advance(2_000);
    round(&world).await;
    assert_eq!(state(&world, &id), "done - -");
    {
        let received = world.around.sim.received.lock().unwrap();
        let [first, second] = received.as_slice() else {
            panic!("two attempts")
        };
        assert_eq!(first.instruction, second.instruction);
        assert_eq!(first.permit, second.permit);
        assert_eq!(
            (first.request_number, first.attempt),
            (second.request_number, 1)
        );
        assert_eq!(second.attempt, 2);
    }
    world.around.sim.set(Mode::Busy);
    let busy = pay(&world, 2).await;
    round(&world).await;
    assert_eq!(state(&world, &busy), "not_executed external_busy -");
    world.around.sim.set(Mode::NotSent);
    let late = pay(&world, 3).await;
    round(&world).await;
    world.advance(3_600_000);
    round(&world).await;
    assert_eq!(state(&world, &late), "not_executed connect_failed -");
    // Other content than was stored.
    world.around.sim.set(Mode::Honest);
    world
        .clock
        .0
        .store(START, core::sync::atomic::Ordering::SeqCst);
    let changed = pay(&world, 4).await;
    let mut other = built(None);
    other.content_parts = vec![PersonalText::new("{\"reference\":\"9\"}".to_owned())];
    world
        .around
        .book
        .built
        .lock()
        .unwrap()
        .push((key(4), other));
    round(&world).await;
    assert_eq!(state(&world, &changed), "not_executed - -");
    assert_eq!(world.around.sim.payments(), 1);
}

// Verifies: CNX-010, CNX-013.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_never_pays_twice() {
    let world = ready().await;
    let kill = "CREATE FUNCTION connector.kill_process() RETURNS trigger LANGUAGE plpgsql \
                SECURITY DEFINER AS $$ BEGIN PERFORM pg_terminate_backend(pg_backend_pid()); \
                RETURN NEW; END $$";
    let _ = world.db.ask(kill);
    let trigger = |when: &str| {
        let _ = world.db.ask(&format!(
            "CREATE TRIGGER a_stop BEFORE {when} FOR EACH ROW EXECUTE FUNCTION \
             connector.kill_process()"
        ));
    };
    let remove = || drop(world.db.ask("DROP TRIGGER a_stop ON connector.call"));
    let id = pay(&world, 1).await;
    // Before the attempt is committed: nothing has left.
    trigger("UPDATE OF state ON connector.call");
    round(&world).await;
    assert_eq!(state(&world, &id), "waiting - -");
    assert_eq!(world.around.sim.payments(), 0);
    remove();
    // After it left, before the answer is stored: it counts as unknown and is not sent again.
    trigger("UPDATE OF finished_at ON connector.call");
    round(&world).await;
    assert_eq!(state(&world, &id), "sending - -");
    remove();
    let mut ctx = world.context();
    assert_eq!(
        world.module.recover(&mut ctx, 10).await.unwrap(),
        0,
        "it may still answer"
    );
    world.advance(5_000);
    assert_eq!(world.module.recover(&mut ctx, 10).await.unwrap(), 1);
    assert_eq!(state(&world, &id), "unknown timeout -");
    round(&world).await;
    assert_eq!(world.around.sim.received.lock().unwrap().len(), 1);
    assert_eq!(world.around.sim.payments(), 1);
}

pub(crate) fn direct(world: &World, n: u8, operation: &str, content: &str) -> CallDirectRequest {
    CallDirectRequest {
        connector_id: Code::parse("net-a").unwrap(),
        operation: Code::parse(operation).unwrap(),
        request_key: UuidText::parse(&key(n)).unwrap(),
        content_hash: Hash::parse(&world.module.content_hash([content].into_iter())).unwrap(),
        purpose: Some(Code::parse("enquiry").unwrap()),
        owner_ref: None,
        movement_id: None,
        subject: None,
        consent_id: None,
        content_parts: vec![PersonalText::new(content.to_owned())],
    }
}

/// Ends the program at one step, as a crash does.
struct StopAt(&'static str);

impl Watch for StopAt {
    fn reached(&self, boundary: Boundary, _: &'static std::panic::Location<'static>) {
        assert!(boundary.step != self.0, "stopped at {}", self.0);
    }
}

// Verifies: CNX-021, VER-050.
#[tokio::test(flavor = "multi_thread")]
async fn a_direct_call_that_stops_at_its_key_leaves_only_once() {
    let world = ready().await;
    for (number, step, sent) in [(1, "take", 0), (2, "keep", 1)] {
        let before = world.around.sim.received.lock().unwrap().len();
        let stopping = ConnectorModule::with_boundaries(
            world.clock.clone(),
            Arc::new(SeededRandom::new(8 + u64::from(number))),
            world.around.clone(),
            &[3; 32],
            Boundaries::watched(Arc::new(StopAt(step))),
        );
        let mut ctx = world.context();
        let request = direct(&world, number, "SendNotice", BODY);
        let mut tasks = JoinSet::new();
        tasks.spawn(async move {
            let caller = admitted::<op::CallDirect>(Module::Identity);
            stopping
                .call_direct(&mut ctx, &caller, request)
                .await
                .map(drop)
        });
        let ended = tasks.join_next().await.unwrap();
        assert!(ended.unwrap_err().is_panic(), "{step}");
        let left = world.around.sim.received.lock().unwrap().len() - before;
        assert_eq!(left, sent, "{step}");
        // The repeat, once the key is no longer held, finds the call or makes it for the first time.
        world.advance(121_000);
        let mut ctx = world.context();
        let caller = admitted::<op::CallDirect>(Module::Identity);
        let request = direct(&world, number, "SendNotice", BODY);
        let done = world.module.call_direct(&mut ctx, &caller, request).await;
        assert!(done.unwrap().external_ref.is_some(), "{step}");
        let left = world.around.sim.received.lock().unwrap().len() - before;
        assert_eq!(left, 1, "{step}");
    }
}

// Verifies: CNX-014, CNX-021.
#[tokio::test(flavor = "multi_thread")]
async fn a_secret_is_nowhere_stored_and_an_unknown_direct_call_is_not_sent_again() {
    let world = ready().await;
    let secret = "{\"code\":\"one-time-482913\"}";
    let caller = admitted::<op::CallDirect>(Module::Identity);
    let mut ctx = world.context();
    world.around.sim.set(Mode::Lost);
    for _ in 0..2 {
        let request = direct(&world, 1, "SendNotice", secret);
        let halted = world.module.call_direct(&mut ctx, &caller, request).await;
        let halted = halted.map(|_| ()).unwrap_err();
        assert!(matches!(halted, Halt::Unknown(_)), "{halted:?}");
        assert!(!format!("{halted:?}").contains("482913"));
    }
    assert_eq!(world.around.sim.received.lock().unwrap().len(), 1);
    let dump = world.db.ask(
        "SELECT coalesce(string_agg(t::text, ''), '') FROM (SELECT c::text AS t \
         FROM connector.call AS c UNION ALL SELECT a::text FROM connector.attempt AS a) AS all_rows",
    );
    assert!(dump.contains("SendNotice"));
    assert!(!dump.contains("482913"), "{dump}");
    // Money is never sent directly. Every new intention has a key of its own.
    let caller = admitted::<op::CallDirect>(Module::Identity);
    let request = direct(&world, 2, "SendPayment", secret);
    let refused = world
        .module
        .call_direct(&mut ctx, &caller, request)
        .await
        .map(|_| ());
    assert!(
        format!("{refused:?}").contains("OPERATION_NOT_SUPPORTED"),
        "{refused:?}"
    );
    // A reading is sent once more if it did not leave, and then has no answer.
    world.around.sim.set(Mode::NotSent);
    let caller = admitted::<op::CallDirect>(Module::Identity);
    let request = direct(&world, 3, "LookUpBill", BODY);
    let refused = world
        .module
        .call_direct(&mut ctx, &caller, request)
        .await
        .map(|_| ());
    assert!(format!("{refused:?}").contains("NO_ANSWER"), "{refused:?}");
    assert_eq!(world.around.sim.received.lock().unwrap().len(), 3);
    world.around.sim.set(Mode::Honest);
    let caller = admitted::<op::CallDirect>(Module::Identity);
    let request = direct(&world, 4, "SendNotice", BODY);
    let done = world
        .module
        .call_direct(&mut ctx, &caller, request)
        .await
        .unwrap();
    assert!(done.external_ref.is_some());
    let again = direct(&world, 4, "SendNotice", BODY);
    let repeated = world
        .module
        .call_direct(&mut ctx, &caller, again)
        .await
        .unwrap();
    assert_eq!(repeated.call, done.call);
    assert_eq!(world.around.sim.received.lock().unwrap().len(), 4);
}
