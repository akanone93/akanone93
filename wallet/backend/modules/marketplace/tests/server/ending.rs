// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The end of a partnership: what ends at once, what stays possible, and for how long.

use kit_contract::Caller;
use serde_json::json;

use crate::world::{World, caller, id};

/// A paid request and a mandate of the first partner, which is then ended.
async fn start() -> World {
    let world = World::new().await;
    world.payments("paid");
    world.seed("market.mandate", &crate::keys::mandate_row());
    let partner = id("ptn", "0a");
    world.seed(
        "market.partner_key",
        &format!(
            "INSERT INTO market.partner_key (fingerprint, partner_id, environment, cause_id)
             VALUES (repeat('f', 64), '{partner}', 'live', gen_random_uuid())"
        ),
    );
    world.seed(
        "market.partner",
        &format!("UPDATE market.partner SET state = 'ended' WHERE id = '{partner}'"),
    );
    world
        .as_module(&format!("SELECT market.begin_end('{partner}', 60)"))
        .unwrap();
    world
}

async fn refund(world: &World, key: u32, minor: i64) -> Result<(), String> {
    let request = json!({ "requestId": id("req", "0a"),
        "amount": { "currencyCode": "XAF", "minorUnits": minor.to_string() } });
    let ask = caller("RefundPayment", Caller::Partner);
    world
        .ask(&ask, "RefundPayment", key, request)
        .await
        .map(|_| ())
}

// Verifies: MKT-123. Example: MKT-123/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_ended_partner_only_refunds_and_only_for_the_time_named() {
    let world = start().await;
    let mut context = world.context();
    assert_eq!(world.module.wind_down(&mut context).await.unwrap(), 1);
    assert_eq!(world.module.wind_down(&mut context).await.unwrap(), 0);
    assert_eq!(world.one("SELECT state FROM market.mandate"), "ended");
    assert_eq!(world.others.said().mandates_ended.len(), 1);
    let money = json!({ "currencyCode": "XAF", "minorUnits": "10" });
    let charge = json!({ "mandateId": id("mnd", "0a"), "amount": money, "reference": "R-9" });
    let ask = caller("ChargeMandate", Caller::Partner);
    assert!(world.ask(&ask, "ChargeMandate", 1, charge).await.is_err());
    // More than was paid never; within the time the rest.
    assert_eq!(
        refund(&world, 2, 1_000_000).await,
        Err("WLT-2231".to_owned())
    );
    refund(&world, 3, 1).await.unwrap();
    let id = crate::world::partner("0a");
    let closable = world.module.account_closable(&mut context, id).await;
    assert!(!closable.unwrap(), "refunds are still possible");
    world.seed(
        "market.partner_end",
        "UPDATE market.partner_end SET refund_until = transaction_timestamp()",
    );
    assert_eq!(refund(&world, 4, 1).await, Err("WLT-2231".to_owned()));
    // A refund is still open: the keys stay and staff are told once.
    world.module.wind_down(&mut context).await.unwrap();
    world.module.wind_down(&mut context).await.unwrap();
    let told = world.others.alerts();
    let told = told.iter().filter(|a| **a == "ending_partner_open_money");
    assert_eq!(told.count(), 1);
    let asked = world.others.said().refunds[0].movement;
    world.finished(asked, true).await;
    world.module.wind_down(&mut context).await.unwrap();
    let live = "SELECT count(*) FROM market.partner_key WHERE ended_at IS NULL
        AND partner_id LIKE '%0a'";
    assert_eq!(world.one(live), "0");
    let closable = world.module.account_closable(&mut context, id).await;
    assert!(closable.unwrap());
}

// Verifies: MKT-036, MKT-123.
#[tokio::test(flavor = "multi_thread")]
async fn an_ended_partner_confirms_a_deletion_while_its_keys_live() {
    let world = start().await;
    let (partner, person) = (id("ptn", "0a"), kit_contract::testing::PERSON);
    world.seed(
        "market.access",
        &format!(
            "UPDATE market.access SET customer_no = repeat('q', 26),
                 deletion_state = 'overdue', deletion_due_at = transaction_timestamp()
             WHERE party_id = '{person}' AND partner_id = '{partner}'"
        ),
    );
    let ask = caller("ConfirmDeletion", Caller::Partner);
    let confirm = |no: char| json!({ "customerNo": no.to_string().repeat(26) });
    let unknown = world.ask(&ask, "ConfirmDeletion", 1, confirm('w')).await;
    assert_eq!(unknown, Err("WLT-0004".to_owned()));
    let done = world.ask(&ask, "ConfirmDeletion", 2, confirm('q')).await;
    done.unwrap();
    let again = world.ask(&ask, "ConfirmDeletion", 2, confirm('q')).await;
    again.unwrap();
    assert_eq!(
        world.one("SELECT count(*) FROM market.access WHERE deletion_state = 'confirmed'"),
        "1"
    );
    world.seed(
        "market.access",
        "UPDATE market.access SET deletion_state = 'told' WHERE deletion_state = 'confirmed'",
    );
    world.seed(
        "market.partner_end",
        "UPDATE market.partner_end SET refund_until = transaction_timestamp()",
    );
    let late = world.ask(&ask, "ConfirmDeletion", 3, confirm('q')).await;
    assert_eq!(late, Err("WLT-0004".to_owned()));
}
