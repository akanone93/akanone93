// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A request for money is paid once, also when it is a share of a split.

use kit_contract::Wire;
use kit_db::{Cause, DbError};
use serde_json::{Value, json};
use transfers::{CreateRequestRequest, CreateSplitRequest, TransferApi, op};

use crate::stage::{Stage, money, read};

/// Why an operation in a transaction did not succeed.
#[derive(Debug)]
struct Failed(String);

impl From<DbError> for Failed {
    fn from(fault: DbError) -> Self {
        Self(format!("{fault:?}"))
    }
}

impl Stage {
    /// Beta saves Alpha as a payee; its ID.
    async fn saves_alpha(&self) -> Value {
        let mut ctx = self.own.context("transfers", "stf_1");
        let save = json!({"receiver": {"phone": self.alpha.number}});
        let asked = self.asked::<op::AddPayee>(&self.beta);
        let saved = self.module.add_payee(&mut ctx, &asked, read(&save)).await;
        let saved = saved.map(|s| s.write()).map_err(|e| format!("{e:?}"));
        saved.expect("AddPayee")["payee"]["id"].clone()
    }

    /// Alpha pays the request; a second answer is refused.
    async fn pay_request(&self, request: &Value) {
        let mut ctx = self.own.context("transfers", "stf_1");
        let answer = json!({
            "requestId": request,
            "answer": "TRANSFER_ANSWER_PAY",
            "source": {"walletId": self.alpha.wallet.to_string()},
        });
        let asked = self.asked::<op::AnswerRequest>(&self.alpha);
        let first = self
            .module
            .answer_request(&mut ctx, &asked, read(&answer))
            .await;
        let first = first.map(|a| a.write()).map_err(|e| format!("{e:?}"));
        let first = first.expect("AnswerRequest");
        let again = self
            .module
            .answer_request(&mut ctx, &asked, read(&answer))
            .await;
        let again = again.map(|a| a.write()).map_err(|e| format!("{e:?}"));
        let again = again.expect("the same key again");
        assert_eq!(again["quote"]["quoteId"], first["quote"]["quoteId"]);
        self.confirmed(&self.alpha, "482916").await;

        let asked = self.asked::<op::AnswerRequest>(&self.alpha);
        let second = self
            .module
            .answer_request(&mut ctx, &asked, read(&answer))
            .await;
        assert!(second.is_err(), "a paid request was paid again");
        // The event of the movement marked it.
        let states = "SELECT state FROM transfer.money_request";
        assert_eq!(self.own.ask(states), "paid");
    }
}

// Verifies: TRF-061, TRF-062 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_request_for_money_is_paid_once() {
    let stage = Stage::new().await;
    stage.alpha.fund(&stage.world, 10_000).await;
    let mut ctx = stage.own.context("transfers", "stf_1");
    // A request names a saved payee, never a typed value.
    let saved = stage.saves_alpha().await;
    let ask = json!({
        "walletId": stage.beta.wallet.to_string(),
        "payer": {"payeeId": saved},
        "amount": money(1200),
    });
    let asked = stage.asked::<op::CreateRequest>(&stage.beta);
    let cause = Cause::operation("story.CreateRequest");
    let request: CreateRequestRequest = read(&ask);
    let made = ctx
        .transaction_boxed(cause, |tx| {
            let (module, asked) = (&stage.module, &asked);
            let request = request.clone();
            Box::pin(async move {
                let made = module.create_request(tx, asked, request).await;
                made.map_err(|e| Failed(format!("{e:?}")))
            })
        })
        .await;
    let made = made.map(|m| m.write()).map_err(|e| format!("{e:?}"));
    let made = made.expect("CreateRequest");

    stage.pay_request(&made["request"]["id"]).await;
    let total = stage.last_quote().total.minor_units();
    stage.holds(10_000 - total, 1200).await;
}

// Verifies: TRF-068 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_share_of_a_split_is_asked_for_and_paid() {
    let stage = Stage::new().await;
    stage.alpha.fund(&stage.world, 10_000).await;
    let mut ctx = stage.own.context("transfers", "stf_1");
    // A share is asked only of somebody the owner has as a payee.
    stage.saves_alpha().await;
    let split = json!({
        "total": money(2000),
        "mode": "TRANSFER_SPLIT_MODE_INDIVIDUAL",
        "shares": [
            {"partyId": stage.alpha.party.to_string(), "amount": money(900)},
            {"partyId": stage.beta.party.to_string(), "amount": money(1100)},
        ],
    });
    let asked = stage.asked::<op::CreateSplit>(&stage.beta);
    let cause = Cause::operation("story.CreateSplit");
    let request: CreateSplitRequest = read(&split);
    let made = ctx
        .transaction_boxed(cause, |tx| {
            let (module, asked) = (&stage.module, &asked);
            let request = request.clone();
            Box::pin(async move {
                let made = module.create_split(tx, asked, request).await;
                made.map_err(|e| Failed(format!("{e:?}")))
            })
        })
        .await;
    let made = made.map(|m| m.write()).map_err(|e| format!("{e:?}"));
    let made = made.expect("CreateSplit");

    stage
        .pay_request(&made["split"]["shares"][0]["requestId"])
        .await;
    let total = stage.last_quote().total.minor_units();
    stage.holds(10_000 - total, 900).await;
}
