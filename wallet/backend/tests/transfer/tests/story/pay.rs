// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The first payment: name check, quote, PIN and phone key, money there once.

use kit_contract::Wire;
use movement::MovementState;
use serde_json::json;
use transfers::{TransferApi, op};

use crate::stage::{Stage, read};

// Verifies: TRF-001.
// Verifies: TRF-010.
#[tokio::test(flavor = "multi_thread")]
async fn alpha_pays_beta_once_with_pin_and_phone_key() {
    let stage = Stage::new().await;
    let (world, alpha, beta) = (&stage.world, &stage.alpha, &stage.beta);
    alpha.fund(world, 10_000).await;
    let mut ctx = stage.own.context("transfers", "stf_1");

    let named = json!({"receiver": {"phone": beta.number}, "name": "Beta"});
    let asked = stage.asked::<op::CheckPayee>(alpha);
    let checked = stage
        .module
        .check_payee(&mut ctx, &asked, read(&named))
        .await;
    let checked = checked.map(|c| c.write()).map_err(|e| format!("{e:?}"));
    let checked = checked.expect("CheckPayee with a typed name");
    let check = checked["check"]["checkId"].clone();
    let repeated = stage
        .module
        .check_payee(&mut ctx, &asked, read(&named))
        .await;
    assert_eq!(repeated.ok().unwrap().write()["check"]["checkId"], check);

    let order = |source: String| {
        json!({
            "source": {"walletId": source},
            "receiver": {"phone": beta.number},
            "amount": {"currencyCode": "ETB", "minorUnits": "2500"},
            "name": "Beta",
            "acceptedCheckId": check,
        })
    };
    // Nobody pays from the wallet of another person.
    let asked = stage.asked::<op::Prepare>(alpha);
    let theirs = read(&order(beta.wallet.to_string()));
    let refused = stage.module.prepare(&mut ctx, &asked, theirs).await;
    assert!(refused.is_err(), "another person's wallet was taken");
    let asked = stage.asked::<op::Prepare>(alpha);
    let own = order(alpha.wallet.to_string());
    let prepared = stage.module.prepare(&mut ctx, &asked, read(&own)).await;
    let prepared = prepared.map(|p| p.write()).map_err(|e| format!("{e:?}"));
    let prepared = prepared.expect("Prepare");
    let repeated = stage.module.prepare(&mut ctx, &asked, read(&own)).await;
    let repeated = repeated.map(|p| p.write()).map_err(|e| format!("{e:?}"));
    let repeated = repeated.expect("the same key again");
    assert_eq!(repeated["quote"]["quoteId"], prepared["quote"]["quoteId"]);
    let quote = stage.last_quote();
    assert_eq!(
        prepared["quote"]["quoteId"],
        json!(quote.quote_id.to_string())
    );

    let before = beta.available(world).await;
    let ready = alpha.approve(world, &quote, "482916").await.unwrap();
    let paid = alpha.submit(world, &ready).await.unwrap();
    assert_eq!(paid.state, MovementState::Completed);
    let again = alpha.submit(world, &ready).await.unwrap();
    assert_eq!(again.movement_id, paid.movement_id);

    assert_eq!(beta.available(world).await, before + 2500);
    // What leaves Alpha is the total that was shown, charges and all.
    assert_eq!(
        alpha.available(world).await,
        10_000 - quote.total.minor_units()
    );
    assert!(quote.total.minor_units() >= 2500);
    for who in [alpha, beta] {
        let history = who.history(world).await;
        let of_payment = history.iter().filter(|m| m.movement_id == paid.movement_id);
        assert_eq!(of_payment.count(), 1);
    }
    let events = format!(
        "movement.kit_outbox WHERE subject::text = '{}'",
        paid.movement_id
    );
    assert_eq!(world.count(&events), 1);
}
