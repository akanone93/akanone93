// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A schedule of `transfers` that sends money to a saved account outside: only under a mandate
//! that the person confirmed for exactly this account, and only as a transfer to it.

use kit_contract::Module;
use movement::{
    MovementError, MovementMandateUse, MovementProof, MovementQuote, QuoteRequest, SubmitRequest,
    SubmitResponse, op,
};

use crate::debits::{asked, by_hand, denied, forged, mandate, quote, refused};
use crate::mandates::module;
use crate::world::{World, code};

/// The transfer of one execution, otherwise like the debit of [`asked`].
fn transfer(mut request: QuoteRequest, kind: &str) -> QuoteRequest {
    request.movement_type = code(kind);
    request.structured_reference = None;
    request
}

async fn quoted(world: &World, request: QuoteRequest) -> Result<MovementQuote, movement::Fault> {
    let admitted = module::<op::Quote>(world, Module::Transfers, None);
    let answer = world
        .engine
        .quote(&mut world.context(), &admitted, request)
        .await?;
    Ok(answer.quote)
}

async fn submit(
    world: &World,
    quote: &MovementQuote,
    used: MovementMandateUse,
) -> Result<SubmitResponse, movement::Fault> {
    let request = SubmitRequest {
        quote_id: quote.quote_id,
        proofs: vec![MovementProof::Mandate(used)],
        confirm_duplicate: true,
        note_ref: None,
    };
    let admitted = module::<op::Submit>(world, Module::Transfers, None);
    world
        .engine
        .submit(&mut world.context(), &admitted, request)
        .await
}

// Verifies: TRF-040, TRF-046, MOV-053 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_schedule_pays_the_account_of_its_mandate_once_and_no_other() {
    for kind in ["bank_transfer_out", "instant_out"] {
        let world = World::new().await;
        let alice = world.person(1_000_000).await;
        let (payee, other) = (world.payee(&alice), world.payee(&alice));
        let id = mandate(&world, Module::Transfers, &alice, payee)
            .await
            .unwrap();
        let of = |to, units, id| transfer(asked(&alice, to, units, "-", Some(id)), kind);
        for wrong in [
            of(other, 100, id),
            of(payee, 5_001, id),
            asked(&alice, payee, 100, "d-1", Some(id)),
        ] {
            let asked = quoted(&world, wrong).await;
            assert!(asked.is_err(), "{asked:?}");
        }
        // Another module does not use it, and payments carries no such transfer.
        refused(
            quote(&world, of(payee, 100, id)).await,
            MovementError::MandateNotValid,
        );
        let of_payments = mandate(&world, Module::Payments, &alice, payee)
            .await
            .unwrap();
        refused(
            quote(&world, of(payee, 100, of_payments)).await,
            MovementError::TypeNotAvailable,
        );

        let used = MovementMandateUse {
            mandate_id: id,
            execution: 1,
            order: None,
        };
        let first = quoted(&world, of(payee, 5_000, id)).await.unwrap();
        let second = quoted(&world, of(payee, 5_000, id)).await.unwrap();
        let sent = submit(&world, &first, used.clone()).await.unwrap();
        // One execution moves money once, also from a second quote.
        let twice = submit(&world, &second, used).await;
        assert!(
            twice.is_err() || twice.is_ok_and(|t| t.movement.state.code() == "refused"),
            "{kind}"
        );
        world.work().await;
        world.work().await;
        assert_eq!(world.outside.sea.sent.lock().unwrap().len(), 1, "{kind}");
        let state = world.state_of(&sent.movement);
        assert!(matches!(state.as_str(), "pending" | "completed"), "{state}");
    }
}

// Verifies: TRF-040, MOV-057 (I, S). After the end of the mandate nothing leaves.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_leaves_after_the_end_of_the_mandate() {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    let payee = world.payee(&alice);
    let id = mandate(&world, Module::Transfers, &alice, payee)
        .await
        .unwrap();
    let request = transfer(
        asked(&alice, payee, 100, "-", Some(id)),
        "bank_transfer_out",
    );
    let waits = quoted(&world, request.clone()).await.unwrap();
    let admitted = module::<op::EndMandate>(&world, Module::Transfers, None);
    let end = movement::EndMandateRequest { mandate_id: id };
    world
        .engine
        .end_mandate(&mut world.context(), &admitted, end)
        .await
        .unwrap();
    refused(
        quoted(&world, request).await,
        MovementError::MandateNotValid,
    );
    let used = MovementMandateUse {
        mandate_id: id,
        execution: 1,
        order: None,
    };
    let late = submit(&world, &waits, used).await;
    assert!(late.is_err() || late.is_ok_and(|l| l.movement.state.code() == "refused"));
    world.work().await;
    assert!(world.outside.sea.sent.lock().unwrap().is_empty());
}

// Verifies: TRF-040 (S). The role of the module cannot send without the mandate of the account.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_lets_no_other_mandate_send_money_out() {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    let (payee, other) = (world.payee(&alice), world.payee(&alice));
    for (reference, to) in [("g-a", payee), ("g-b", other)] {
        let id = mandate(&world, Module::Payments, &alice, to).await.unwrap();
        quote(&world, asked(&alice, to, 100, reference, Some(id)))
            .await
            .unwrap();
    }
    // A mandate of payments sends no transfer.
    for (n, kind) in [(1, "bank_transfer_out"), (2, "instant_out")] {
        let answer = forged(&world, n, "g-a", kind, Some("g-a"), None);
        denied(answer, "a debit needs the mandate of its payee");
    }
    // Nobody marks a mandate of another module, or one in force, as one for a payee outside.
    let mark = "INSERT INTO movement.mandate_payee (mandate_id) \
        SELECT id FROM movement.mandate LIMIT 1";
    denied(
        by_hand(&world, &[mark]),
        "not a mandate for a payee outside",
    );
}
