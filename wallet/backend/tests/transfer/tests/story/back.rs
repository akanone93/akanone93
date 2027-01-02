// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money goes back: sent by the receiver, or on a recall that the receiver accepts.

use kit_contract::Wire;
use serde_json::json;
use transfers::{TransferApi, op};

use crate::stage::{Stage, money, read};

// Verifies: TRF-070 (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_receiver_sends_money_back_once() {
    let stage = Stage::new().await;
    let paid = Box::pin(stage.paid(2500)).await;
    // The way back costs a fee like any payment.
    stage.beta.fund(&stage.world, 1_000).await;
    let left = stage.alpha.available(&stage.world).await;
    let mut ctx = stage.own.context("transfers", "stf_1");
    let order = |units: i64| {
        json!({
            "source": {"walletId": stage.beta.wallet.to_string()},
            "returnOf": paid.movement_id.to_string(),
            "amount": money(units),
        })
    };
    // More than came cannot go back.
    let asked = stage.asked::<op::Prepare>(&stage.beta);
    let too_much = stage
        .module
        .prepare(&mut ctx, &asked, read(&order(2501)))
        .await;
    assert!(too_much.is_err(), "more went back than came");

    let asked = stage.asked::<op::Prepare>(&stage.beta);
    let back = stage
        .module
        .prepare(&mut ctx, &asked, read(&order(2500)))
        .await;
    let back = back.map(|p| p.write()).map_err(|e| format!("{e:?}"));
    back.expect("Prepare of the way back");
    stage.confirmed(&stage.beta, "739154").await;
    let fee = stage.last_quote().total.minor_units() - 2500;
    assert!(fee >= 0, "less than the amount left Beta");
    stage.holds(left + 2500, 1_000 - fee).await;
}

// Verifies: TRF-073, TRF-074 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_recall_that_the_receiver_accepts_brings_the_money_back() {
    let stage = Stage::new().await;
    let paid = Box::pin(stage.paid(2500)).await;
    stage.beta.fund(&stage.world, 1_000).await;
    let left = stage.alpha.available(&stage.world).await;
    let mut ctx = stage.own.context("transfers", "stf_1");
    let recall = json!({"movementId": paid.movement_id.to_string(), "reason": "wrong_receiver"});
    let asked = stage.asked::<op::RequestRecall>(&stage.alpha);
    let made = stage
        .module
        .request_recall(&mut ctx, &asked, read(&recall))
        .await;
    let made = made.map(|m| m.write()).map_err(|e| format!("{e:?}"));
    let made = made.expect("RequestRecall");

    let answer = json!({"recallId": made["recall"]["id"], "accept": true});
    // Only the receiver answers.
    let asked = stage.asked::<op::AnswerRecall>(&stage.alpha);
    let own = stage
        .module
        .answer_recall(&mut ctx, &asked, read(&answer))
        .await;
    assert!(own.is_err(), "the sender answered their own recall");

    let asked = stage.asked::<op::AnswerRecall>(&stage.beta);
    let accepted = stage
        .module
        .answer_recall(&mut ctx, &asked, read(&answer))
        .await;
    let accepted = accepted.map(|a| a.write()).map_err(|e| format!("{e:?}"));
    let accepted = accepted.expect("AnswerRecall");
    let again = stage
        .module
        .answer_recall(&mut ctx, &asked, read(&answer))
        .await;
    let again = again.map(|a| a.write()).map_err(|e| format!("{e:?}"));
    let again = again.expect("the same key again");
    assert_eq!(again["quote"]["quoteId"], accepted["quote"]["quoteId"]);
    stage.confirmed(&stage.beta, "739154").await;
    let fee = stage.last_quote().total.minor_units() - 2500;
    stage.holds(left + 2500, 1_000 - fee).await;
    let told = stage.own.ask("SELECT state FROM transfer.recall");
    assert_eq!(told, "accepted");
}
