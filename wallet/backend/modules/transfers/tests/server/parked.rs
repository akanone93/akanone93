// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks that were parked: the same request, recall, answer or return from two sides at the
//! same moment has one effect.

use transfers::*;

use crate::abroad::{report, sent, told};
use crate::recalls::{paid, recall, send_back};
use crate::requests::{answer, asking, create, world};
use crate::world::*;

// Verifies: TRF-066 (C).
#[tokio::test(flavor = "multi_thread")]
async fn one_reference_of_the_network_at_once_asks_one_person() {
    let world = world().await;
    let asked = |payer: u32| NetworkRequest {
        reference: "net-1".to_owned(),
        payer_phone: phone(payer),
        account: BankAccount {
            bank_code: "BANKA".to_owned(),
            number: "100200305".to_owned(),
        },
        amount: birr(500),
        note: None,
    };
    let send = async |payer: u32| {
        let mut context = world.context();
        world
            .module
            .network_request(&mut context, &asked(payer))
            .await
    };
    let done = tokio::join!(send(0), send(2), send(0), send(2), send(0));
    assert_eq!(world.count("money_request"), 1, "{done:?}");
    assert_eq!(world.count("network_account"), 1);
    // Told again, it is the same one still.
    let _ = send(2).await;
    assert_eq!(world.count("money_request"), 1);
}

// Verifies: TRF-073 (C).
#[tokio::test(flavor = "multi_thread")]
async fn one_payment_is_recalled_once_at_the_same_moment() {
    let world = paid().await;
    let done = tokio::join!(
        recall(&world, true, 3),
        recall(&world, true, 4),
        recall(&world, true, 5),
    );
    let done = [done.0, done.1, done.2];
    assert_eq!(done.iter().filter(|one| one.is_ok()).count(), 1, "{done:?}");
    assert_eq!(world.count("recall"), 1);
}

// Verifies: TRF-070 (C).
#[tokio::test(flavor = "multi_thread")]
async fn money_sent_back_at_the_same_moment_is_never_more_than_came() {
    let world = paid().await;
    let done = tokio::join!(
        send_back(&world, 3, 5_000),
        send_back(&world, 4, 5_000),
        send_back(&world, 5, 5_000),
    );
    let done = [done.0, done.1, done.2];
    assert_eq!(done.iter().filter(|one| one.is_ok()).count(), 1, "{done:?}");
    assert_eq!(world.count("money_back"), 1);
}

// Verifies: TRF-062 (C).
#[tokio::test(flavor = "multi_thread")]
async fn one_request_answered_at_the_same_moment_has_one_payment() {
    let world = world().await;
    let id = create(&world, 1, asking(2, 8_000)).await.unwrap();
    let done = tokio::join!(
        answer(&world, 2, &id, "PAY"),
        answer(&world, 3, &id, "PAY"),
        answer(&world, 4, &id, "DECLINE"),
    );
    let paid = [done.0, done.1]
        .iter()
        .filter(|one| one.as_ref().is_ok_and(|one| one.quote.is_some()))
        .count();
    assert_ne!(paid == 1, done.2.is_ok());
    assert_eq!(world.count("request_quote"), u32::try_from(paid).unwrap());
}

// Verifies: TRF-035 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_return_from_abroad_told_at_once_is_credited_once() {
    let world = World::new().await;
    world.around.state().rules.return_at_original_rate = true;
    world.around.state().returns = Returns::Sent;
    let (_, amount) = sent(&world).await;
    let again = || told(&world, report(RemitStatus::Returned, amount));
    let done = tokio::join!(again(), again(), again());
    assert!(done.0 || done.1 || done.2, "{done:?}");
    assert_eq!(world.count("remit_return"), 1);
}
