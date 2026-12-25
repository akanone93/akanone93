// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A program that dies at any step of a flow and is asked again with the same key ends where
//! it would have ended: one effect.

use core::panic::Location;
use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use kit_contract::Caller;
use kit_contract::testing::COMPANY;
use kit_flow::{Boundaries, Boundary, Watch};
use serde_json::{Value, json};

use crate::world::{World, art, caller, id, partner_side};

struct Dies {
    left: AtomicU32,
}

impl Watch for Dies {
    fn reached(&self, boundary: Boundary, _: &'static Location<'static>) {
        let left = self.left.fetch_sub(1, Ordering::SeqCst);
        assert!(left != 0, "the program dies at {boundary:?}");
    }
}

/// Runs the flow once for each of its boundaries, dies there and repeats it. `effects` is a
/// question to the database with this one answer when the flow has happened once.
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn survives(
    start: impl AsyncFn() -> World,
    name: &'static str,
    request: Value,
    effects: &str,
) {
    let kind = match name {
        "ApplyAsPartner" | "SubmitVersion" => partner_side(name),
        "OpenMiniApp" | "RequestScopes" | "PreparePayment" | "ApproveMandate" | "EndMandate" => {
            Caller::Customer
        }
        "ExchangeCode" | "RefundPayment" | "ChargeMandate" => Caller::Partner,
        _ => Caller::Staff,
    };
    let mut died = 0;
    for step in 0.. {
        let world = start().await;
        let mortal = Arc::new(Dies {
            left: AtomicU32::new(step),
        });
        let mut watched = world.clone();
        watched.module = world.module.clone().watched_by(Boundaries::watched(mortal));
        let (first_ask, body) = (caller(name, kind), request.clone());
        let first = tokio::spawn(async move { watched.ask(&first_ask, name, 1, body).await }).await;
        if let Ok(done) = first {
            done.unwrap();
            break;
        }
        died += 1;
        let ask = caller(name, kind);
        world.ask(&ask, name, 1, request.clone()).await.unwrap();
        world.ask(&ask, name, 1, request.clone()).await.unwrap();
        assert_eq!(world.one(effects), "1", "{name} at step {step}");
    }
    assert!(died > 0, "{name} has no boundary");
}

// Verifies: MKT-001, MKT-002.
#[tokio::test(flavor = "multi_thread")]
async fn an_application_survives_a_crash_at_every_step() {
    let request = json!({ "contractRef": "doc.contract", "dpaRef": "doc.dpa",
        "incidentContactsRef": "vault.contacts", "bankAccountRef": "vault.bank" });
    let effects = "SELECT count(*) FROM market.partner WHERE state = 'checking'";
    survives(World::empty, "ApplyAsPartner", request, effects).await;
}

// Verifies: MKT-014.
#[tokio::test(flavor = "multi_thread")]
async fn a_submission_survives_a_crash_at_every_step() {
    let start = async || {
        let world = World::new().await;
        world.add_version("0a", 2, "draft", &art('b'));
        world
    };
    let request = json!({ "miniAppId": id("mna", "0a"), "versionNumber": 2, "revision": 1 });
    let effects = "SELECT count(*) FROM market.version WHERE state = 'testing'";
    survives(start, "SubmitVersion", request, effects).await;
}

// Verifies: MKT-018, MKT-020.
#[tokio::test(flavor = "multi_thread")]
async fn an_opening_and_a_restart_survive_a_crash_at_every_step() {
    let request = json!({ "miniAppId": id("mna", "0a") });
    let effects = "SELECT count(*) FROM market.request WHERE operation = 'OpenMiniApp'";
    survives(World::new, "OpenMiniApp", request, effects).await;
    let start = async || {
        let world = World::new().await;
        world.stopped();
        world
    };
    let request = json!({ "miniAppId": id("mna", "0a"), "reasonCode": "fixed" });
    let effects = "SELECT count(*) FROM market.version AS v
        JOIN market.mini_app AS a ON a.id = v.mini_app_id
        WHERE v.state = 'rolling_out' AND a.resumed_at IS NOT NULL";
    survives(start, "ResumeMiniApp", request, effects).await;
}

// Verifies: MKT-002.
#[tokio::test(flavor = "multi_thread")]
async fn a_decision_survives_a_crash_at_every_step() {
    let start = async || {
        let world = World::empty().await;
        world.add_partner("0a", COMPANY, "checking");
        world
    };
    let money = json!({ "currencyCode": "XAF", "minorUnits": "100" });
    let request = json!({ "partnerId": id("ptn", "0a"), "decision": "MARKET_DECISION_APPROVE",
        "reasonCode": "complete", "feeCode": "partner.share",
        "limits": { "perPayment": money, "perDay": money, "perMandate": money } });
    let effects = "SELECT count(*) FROM market.partner WHERE state = 'active'";
    survives(start, "DecidePartner", request, effects).await;
}

// Verifies: MKT-030, MKT-033.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_and_its_exchange_survive_a_crash_at_every_step() {
    let request = json!({ "miniAppId": id("mna", "0a"), "versionNumber": 1,
        "scopes": ["MARKET_SCOPE_NAME"] });
    let effects = "SELECT count(*) FROM market.access_code";
    survives(World::new, "RequestScopes", request, effects).await;
    let start = async || {
        let world = World::new().await;
        world.granted();
        world
    };
    let effects = "SELECT count(*) FROM market.access_code WHERE used_at IS NOT NULL";
    survives(start, "ExchangeCode", json!({ "code": "tok-1" }), effects).await;
}

// Verifies: MKT-043, MKT-046.
#[tokio::test(flavor = "multi_thread")]
async fn a_sheet_and_a_refund_survive_a_crash_at_every_step() {
    let start = async || {
        let world = World::new().await;
        world.payments("open");
        world
    };
    let request = json!({ "requestId": id("req", "0a") });
    let effects = "SELECT count(*) FROM market.payment_request WHERE state = 'reviewing'";
    survives(start, "PreparePayment", request, effects).await;
    let start = async || {
        let world = World::new().await;
        world.payments("paid");
        world
    };
    let request = json!({ "requestId": id("req", "0a"),
        "amount": { "currencyCode": "XAF", "minorUnits": "500" } });
    let effects = "SELECT count(*) FROM market.refund";
    survives(start, "RefundPayment", request, effects).await;
}

// Verifies: MKT-050, MKT-052.
#[tokio::test(flavor = "multi_thread")]
async fn a_mandate_and_its_charge_survive_a_crash_at_every_step() {
    let limited = async || {
        let world = World::new().await;
        world.with_limits(100_000);
        world
    };
    let money = json!({ "currencyCode": "XAF", "minorUnits": "500" });
    let request = json!({ "miniAppId": id("mna", "0a"), "maxPerCharge": money,
        "maxPerPeriod": money, "period": "MARKET_PERIOD_MONTH",
        "validTo": "2099-01-01T00:00:00.000Z" });
    let effects = "SELECT count(*) FROM market.mandate";
    survives(limited, "ApproveMandate", request, effects).await;
    let start = async || {
        let world = World::new().await;
        world.mandates(1000);
        world
    };
    let request = json!({ "mandateId": id("mnd", "0a"), "amount": money, "reference": "R-1" });
    let effects = "SELECT count(*) FROM market.charge";
    survives(start, "ChargeMandate", request, effects).await;
    let request = json!({ "mandateId": id("mnd", "0a") });
    let effects = "SELECT count(*) FROM market.mandate WHERE state = 'ended'";
    survives(start, "EndMandate", request, effects).await;
}
