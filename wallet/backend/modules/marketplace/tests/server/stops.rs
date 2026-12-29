// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stopping at once, restarting by two others, and the figures that stop a mini app.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use kit_contract::testing::{Ask, PERSON};
use kit_contract::{Approval, Caller, Code};
use kit_db::Cause;
use kit_ids::PartyId;
use marketplace::{Fault, HealthReport};
use serde_json::json;

use crate::world::{World, app, caller, id, operation, said};

fn stop(end: &str) -> serde_json::Value {
    json!({ "miniAppId": id("mna", end), "reasonCode": "incident" })
}

fn refused(done: Result<serde_json::Value, String>, code: &str) {
    assert_eq!(done, Err(code.to_owned()));
}

// Verifies: MKT-006, MKT-020, MKT-022.
// Example: MKT-020/a.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_stop_nothing_is_opened_asked_or_paid() {
    let world = World::new().await;
    world.customer_opens(1, "0a").await.unwrap();
    world.staff_do("StopMiniApp", 2, stop("0a")).await.unwrap();
    // Not even the repeat of an opening that was answered before.
    refused(world.customer_opens(1, "0a").await, "WLT-2203");
    refused(world.customer_opens(3, "0a").await, "WLT-2203");
    assert!(world.may_use("0a", 1).await.contains("WLT-2203"));
    assert!(
        world
            .may_call("https://shop.example", "requestPayment")
            .await
            .contains("WLT-2203")
    );
    assert_eq!(world.may_use("0g", 1).await, "ok");
    assert!(world.others.alerts().contains(&"mini_app_stopped"));
}

// Verifies: MKT-020, MKT-022.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "the submission runs beside the stop"
)]
async fn a_stop_waits_for_a_submission_that_holds_the_gate_and_then_holds() {
    let world = World::new().await;
    let held = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    let submission = {
        let (world, held, finished) = (world.clone(), held.clone(), finished.clone());
        tokio::spawn(async move {
            let (module, person) = (&world.module, PartyId::parse(PERSON).unwrap());
            let (held, finished) = (&held, &finished);
            let done = world
                .context()
                .transaction_boxed(Cause::operation("market.Test"), |tx| {
                    Box::pin(async move {
                        module.may_use(tx, person, app("0a"), 1).await?;
                        held.store(true, Ordering::SeqCst);
                        std::thread::sleep(core::time::Duration::from_millis(1500));
                        finished.store(true, Ordering::SeqCst);
                        Ok::<_, Fault>(())
                    })
                })
                .await;
            said(done)
        })
    };
    while !held.load(Ordering::SeqCst) {
        tokio::task::yield_now().await;
    }
    world.staff_do("StopMiniApp", 1, stop("0a")).await.unwrap();
    assert!(
        finished.load(Ordering::SeqCst),
        "the stop went ahead of the submission"
    );
    assert_eq!(submission.await.unwrap(), "ok");
    assert!(world.may_use("0a", 1).await.contains("WLT-2203"));
}

// Verifies: MKT-019, MKT-020.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_needs_two_persons_who_did_not_stop() {
    let world = World::new().await;
    refused(
        world.partner_does("StopMiniApp", 1, stop("0g")).await,
        "WLT-0004",
    );
    let whole = json!({ "partnerId": id("ptn", "0g"), "reasonCode": "incident" });
    refused(
        world.partner_does("StopMiniApp", 2, whole).await,
        "WLT-0005",
    );
    world.staff_do("StopMiniApp", 3, stop("0a")).await.unwrap();
    let resume = stop("0a");
    let alone =
        caller("ResumeMiniApp", Caller::Staff).showing(&[Approval::Permission, Approval::Reason]);
    refused(
        world.ask(&alone, "ResumeMiniApp", 4, resume.clone()).await,
        "WLT-0012",
    );
    // The one who stopped is one of the two.
    refused(
        world.staff_do("ResumeMiniApp", 5, resume.clone()).await,
        "WLT-0005",
    );
    refused(world.customer_opens(6, "0a").await, "WLT-2203");
    // The partner stops its own; staff restart it, and nobody else.
    world
        .partner_does("StopMiniApp", 7, stop("0a"))
        .await
        .unwrap();
    assert!(Ask::new(operation("ResumeMiniApp"), Caller::Partner).is_none());
    let back = format!(
        "UPDATE market.mini_app SET stoppers = '{{}}' WHERE id = '{}'",
        id("mna", "0a")
    );
    assert!(world.as_module(&back).is_err());
    refused(world.customer_opens(9, "0a").await, "WLT-2203");
}

// Verifies: MKT-019.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_partner_stopped_runs_again_after_two_staff_members() {
    let world = World::new().await;
    world
        .partner_does("StopMiniApp", 1, stop("0a"))
        .await
        .unwrap();
    refused(world.customer_opens(2, "0a").await, "WLT-2203");
    world
        .staff_do("ResumeMiniApp", 3, stop("0a"))
        .await
        .unwrap();
    world.customer_opens(4, "0a").await.unwrap();
}

fn report(name: &str, end: &str, calls: u32, errors: u32, complaints: u32) -> HealthReport {
    HealthReport {
        report_id: Code::parse(name).unwrap(),
        mini_app: app(end),
        calls,
        errors,
        complaints,
    }
}

async fn counted(world: &World, report: HealthReport) -> bool {
    let mut context = world.context();
    world
        .module
        .report_health(&mut context, &report)
        .await
        .unwrap()
}

// Verifies: MKT-021.
// Example: MKT-021/a.
#[tokio::test(flavor = "multi_thread")]
async fn only_enough_calls_of_the_own_mini_app_can_stop_it() {
    let world = World::new().await;
    // Too few calls, the limit itself, and a repeat of a report do not stop.
    assert!(!counted(&world, report("few", "0a", 199, 199, 99)).await);
    assert!(!counted(&world, report("few", "0a", 199, 199, 99)).await);
    assert!(!counted(&world, report("limit", "0g", 300, 15, 0)).await);
    assert_eq!(world.may_use("0g", 1).await, "ok");
    assert!(counted(&world, report("above", "0g", 300, 24, 0)).await);
    assert!(world.may_use("0g", 1).await.contains("WLT-2203"));
    assert_eq!(world.may_use("0a", 1).await, "ok");
    assert!(world.others.alerts().contains(&"mini_app_stopped"));
    let mut context = world.context();
    let wrong = report("wrong", "0a", 1, 2, 0);
    let done = world.module.report_health(&mut context, &wrong).await;
    assert!(said(done).contains("errors"));
    // After a restart, what was counted before is not counted again.
    world
        .staff_do("ResumeMiniApp", 1, stop("0g"))
        .await
        .unwrap();
    assert!(!counted(&world, report("after", "0g", 1, 1, 0)).await);
    assert_eq!(world.may_use("0g", 1).await, "ok");
}

// Verifies: MKT-065.
#[tokio::test(flavor = "multi_thread")]
async fn a_missed_service_level_is_shown_and_told_once() {
    let world = World::new().await;
    let missed = |world: &World| {
        let told = world.others.alerts();
        told.iter()
            .filter(|a| **a == "service_level_missed")
            .count()
    };
    // Without agreed levels nothing is missed.
    counted(&world, report("before", "0a", 100, 50, 0)).await;
    assert_eq!(missed(&world), 0);
    world.seed("market.health_report", "DELETE FROM market.health_report");
    world.seed(
        "market.partner",
        "UPDATE market.partner SET level_availability = 990000, level_errors = 10000,
            level_success = 900000, level_complaints = 3",
    );
    counted(&world, report("good", "0a", 100, 1, 3)).await;
    assert_eq!(missed(&world), 0, "the levels themselves are met");
    counted(&world, report("bad", "0a", 10, 1, 0)).await;
    counted(&world, report("worse", "0a", 10, 1, 0)).await;
    assert_eq!(missed(&world), 1);
    let body = json!({ "partnerId": id("ptn", "0a") });
    let shown = world.partner_does("GetHealth", 1, body).await.unwrap();
    assert_eq!(shown["missed"], json!(["availability", "errors"]));
    assert_eq!(shown["serviceLevels"]["complaints"], "3");
    // A new kind of miss is told, and after a good time the same one again.
    counted(&world, report("loud", "0a", 1, 0, 9)).await;
    assert_eq!(missed(&world), 2);
    world.seed("market.health_report", "DELETE FROM market.health_report");
    counted(&world, report("calm", "0a", 100, 0, 0)).await;
    counted(&world, report("again", "0a", 10, 9, 0)).await;
    assert_eq!(missed(&world), 3);
    let alone = world.as_module("UPDATE market.partner SET level_errors = 1000000");
    let alone = alone.unwrap_err();
    assert!(
        alone.contains("service levels come with the approval"),
        "{alone}"
    );
}
