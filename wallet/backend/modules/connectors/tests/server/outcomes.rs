// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Enquiry, final result and contradiction.

use connectors::{
    CloseCallRequest, ConnectorAnswerClass as Class, ConnectorApi, ConnectorCloseResult,
    ConnectorDetail as Detail, ConnectorEvidence, EnquireRequest, op,
};
use kit_contract::{Code, Module, UuidText};
use kit_db::Cause;
use proofs::SeenResult;

use crate::calls::{admitted, key, pay, payment, round, state};
use crate::signer::outcome;
use crate::sim::{Mode, reply};
use crate::world::World;

async fn enquire(world: &World, module: Module, id: &str) -> bool {
    let caller = admitted::<op::Enquire>(module);
    let request = EnquireRequest {
        call_id: UuidText::parse(id).unwrap(),
    };
    let mut ctx = world.context();
    world
        .module
        .enquire(&mut ctx, &caller, request)
        .await
        .is_ok()
}

async fn unknown(world: &World, n: u8) -> String {
    world.around.sim.set(Mode::Lost);
    let id = pay(world, n).await;
    round(world).await;
    assert_eq!(state(world, &id), "unknown connection_lost -");
    id
}

async fn hand_over(world: &World) {
    let mut ctx = world.context();
    world.module.hand_over(&mut ctx, 100).await.unwrap();
}

// Verifies: CNX-016, CNX-019, CNX-024.
// Example: CNX-016/a.
#[tokio::test(flavor = "multi_thread")]
async fn not_known_is_a_proof_only_late_and_with_a_statement() {
    let world = World::new().await;
    world.open("net-a").await;
    let id = unknown(&world, 1).await;
    let both = payment(1, &key(1)).statements();
    let statements = (both.0.as_str(), both.1.as_str());
    let mut absent = reply(Class::NotSent, Some(Detail::NotKnown));
    absent.statement = Some(outcome("net-a", statements, SeenResult::NotExecuted, "-"));
    *world.around.sim.enquiry_answer.lock().unwrap() = Some(absent.clone());
    // The permit still lives: the gate may let the request out.
    world.advance(200_000);
    assert!(enquire(&world, Module::Movement, &id).await);
    assert_eq!(state(&world, &id), "unknown connection_lost -");
    assert_eq!(world.around.sim.enquiries.lock().unwrap().len(), 1);
    // Another module cannot ask, and an enquiry that did not leave proves nothing.
    assert!(!enquire(&world, Module::Payments, &id).await);
    world.advance(3_600_000);
    let unsent = reply(Class::NotSent, Some(Detail::ConnectFailed));
    *world.around.sim.enquiry_answer.lock().unwrap() = Some(unsent);
    assert!(enquire(&world, Module::Movement, &id).await);
    assert!(
        state(&world, &id).starts_with("unknown"),
        "{}",
        state(&world, &id)
    );
    // Without the statement it is no proof either.
    let mut bare = absent.clone();
    bare.statement = None;
    *world.around.sim.enquiry_answer.lock().unwrap() = Some(bare);
    assert!(enquire(&world, Module::Movement, &id).await);
    assert!(state(&world, &id).starts_with("unknown"));
    *world.around.sim.enquiry_answer.lock().unwrap() = Some(absent);
    assert!(enquire(&world, Module::Movement, &id).await);
    assert_eq!(state(&world, &id), "not_executed not_known -");
    // The owner fails to store it and gets the same again.
    *world.around.book.failing.lock().unwrap() = true;
    hand_over(&world).await;
    *world.around.book.failing.lock().unwrap() = false;
    world.advance(2_000);
    hand_over(&world).await;
    world.advance(600_000);
    hand_over(&world).await;
    let results = world.around.book.results.lock().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].call.state, results[1].call.state);
    assert_eq!(
        world.around.sim.received.lock().unwrap().len(),
        1,
        "never sent again"
    );
}

fn close(id: &str, result: ConnectorCloseResult, proof: bool) -> CloseCallRequest {
    CloseCallRequest {
        call_id: UuidText::parse(id).unwrap(),
        result,
        evidence: proof.then_some(ConnectorEvidence::Staff),
        evidence_ref: proof.then(|| Code::parse("case-17").unwrap()),
    }
}

async fn closed(world: &World, module: Module, request: CloseCallRequest) -> bool {
    let caller = admitted::<op::CloseCall>(module);
    let mut ctx = world.context();
    let done = ctx.transaction_boxed(Cause::operation("connector.CloseCall"), |tx| {
        let (caller, request, module) = (&caller, request.clone(), &world.module);
        Box::pin(async move {
            Ok::<_, kit_db::DbError>(module.close_call(tx, caller, request).await.is_ok())
        })
    });
    done.await.unwrap()
}

// Verifies: CNX-014, CNX-020, CNX-024.
#[tokio::test(flavor = "multi_thread")]
async fn money_is_never_given_up_and_a_late_contradiction_keeps_the_final_state() {
    let world = World::new().await;
    world.open("net-a").await;
    let id = unknown(&world, 1).await;
    let given = ConnectorCloseResult::GivenUp;
    assert!(!closed(&world, Module::Movement, close(&id, given, false)).await);
    let refused = ConnectorCloseResult::Refused;
    assert!(!closed(&world, Module::Movement, close(&id, refused, false)).await);
    assert!(!closed(&world, Module::Payments, close(&id, refused, true)).await);
    assert!(closed(&world, Module::Movement, close(&id, refused, true)).await);
    assert!(state(&world, &id).starts_with("refused"));
    assert!(
        !closed(
            &world,
            Module::Movement,
            close(&id, ConnectorCloseResult::Done, true)
        )
        .await
    );
    assert!(!enquire(&world, Module::Payments, &id).await);
    hand_over(&world).await;
    assert_eq!(world.around.book.results.lock().unwrap().len(), 1);
    // The database keeps a final state whoever asks.
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'connector.Settle', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE connector_write";
    for statement in [
        "UPDATE connector.call SET state = 'done'",
        "UPDATE connector.call SET state = 'sending', finished_at = NULL",
        "UPDATE connector.call SET instruction_id = NULL",
        "UPDATE connector.call SET content_hash = sha256('x')",
    ] {
        let refused = world
            .db
            .psql("connector", &["BEGIN", cause, role, statement, "COMMIT"]);
        assert!(refused.is_err(), "{statement}");
    }
}
