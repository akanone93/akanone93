// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stopping a file, paying failed lines again, waiting for cover and the answer file.

use std::sync::Arc;

use business::BusinessLineState::{Completed, Failed};
use kit_contract::Approval;
use kit_contract::testing::PERSON;
use kit_flow::Boundaries;
use serde_json::{Value, json};

use crate::asking::refused;
use crate::files::{Once, RIGHTS, THREE, both_approve, company};
use crate::world::{World, caller, id};

/// A submitted file of three lines and its order.
async fn submitted(world: &World, key: u32) -> (String, String) {
    let file = world.checked(key, THREE).await.unwrap();
    let sent = world.submit(key + 2, &file).await.unwrap();
    let order = sent["orderId"].as_str().unwrap().to_owned();
    (file, order)
}

async fn stop(world: &World, key: u32, file: &str) -> Result<Value, String> {
    let ask = caller("StopFile").showing(&[Approval::Session]);
    world
        .ask(&ask, "StopFile", key, json!({ "fileId": file }))
        .await
}

async fn reports(world: &World, file: &str, states: &[(u32, business::BusinessLineState)]) {
    let mut context = world.context();
    for (row, state) in states {
        let movement = id("mov", &row.to_string());
        world
            .module
            .line_reported(
                &mut context,
                file,
                *row,
                *state,
                &movement,
                Some("WLT-2000"),
            )
            .await
            .unwrap();
    }
}

// Verifies: BUS-045.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_line_was_provably_not_sent() {
    let (world, vault) = company().await;
    let (file, order) = submitted(&world, 1).await;
    let done = stop(&world, 4, &file).await.unwrap();
    assert_eq!(done["state"], "BUSINESS_FILE_STATE_DISCARDED");
    assert_eq!(
        (done["cancelled"].as_u64(), done["sent"].as_u64()),
        (Some(3), None)
    );
    assert_eq!(stop(&world, 4, &file).await.unwrap(), done);
    assert_eq!(world.order_state(&order), "withdrawn");
    assert_eq!(vault.said().submits, 0);

    let (file, order) = submitted(&world, 10).await;
    // The same moment as the start: nobody has answered for the container.
    vault.said().down = false;
    vault.said().refuses = false;
    both_approve(&world, 13, &order).await;
    assert_eq!(world.file("state", &file), "executing");
    // Movement cancels nothing: all lines are sent.
    refused(stop(&world, 15, &file).await, "WLT-2166");
    vault.said().down = true;
    assert!(stop(&world, 16, &file).await.is_err());
    vault.said().down = false;
    assert_eq!(world.lines(&file), "sending,sending,sending");
    vault.said().unsent = vec![3];
    let done = stop(&world, 16, &file).await.unwrap();
    assert_eq!(done["state"], "BUSINESS_FILE_STATE_STOPPED");
    assert_eq!(
        (done["cancelled"].as_u64(), done["sent"].as_u64()),
        (Some(1), Some(2))
    );
    assert_eq!(world.lines(&file), "sending,cancelled,sending");
    reports(
        &world,
        &file,
        &[(2, Completed), (3, Completed), (4, Failed)],
    )
    .await;
    assert_eq!(world.lines(&file), "completed,cancelled,failed");
    assert_eq!(world.file("state", &file), "stopped");
    let result = format!("SELECT result FROM business.orders WHERE content_id = '{file}'");
    assert_eq!(world.one(&result), "partly");
    // A state is not written past the functions.
    let change =
        format!("UPDATE business.file_line SET state = 'cancelled' WHERE file_id = '{file}'");
    assert!(world.as_module(&change).unwrap_err().contains("42501"));
}

// Verifies: BUS-043, BUS-044. Example: BUS-044/a.
#[tokio::test(flavor = "multi_thread")]
async fn failed_lines_are_paid_again_by_one_new_file() {
    let (world, vault) = company().await;
    let (file, order) = submitted(&world, 1).await;
    both_approve(&world, 4, &order).await;
    let again = json!({ "fileId": file });
    // Refused while the first still runs.
    refused(
        world.does("RepeatFailedLines", 6, again.clone()).await,
        "WLT-2154",
    );
    reports(
        &world,
        &file,
        &[(2, Completed), (3, Failed), (4, Completed)],
    )
    .await;
    let shown = world.does("GetFile", 7, again.clone()).await.unwrap();
    assert_eq!(shown["lines"][1]["reasonCode"], "WLT-2000");
    assert!(shown["answerPart"].as_str().unwrap().len() > 40);
    let (one, two) = tokio::join!(
        world.does("RepeatFailedLines", 8, again.clone()),
        world.does("RepeatFailedLines", 9, again.clone()),
    );
    let copy = one.unwrap()["fileId"].as_str().unwrap().to_owned();
    assert_eq!(two.unwrap()["fileId"], copy.as_str());
    assert_eq!(world.one("SELECT count(*) FROM business.file"), "2");
    // It needs a check and an approval of its own.
    refused(world.submit(10, &copy).await, "WLT-2154");
    let checked = world
        .does("CheckFile", 11, json!({ "fileId": copy }))
        .await
        .unwrap();
    assert_eq!(checked["file"]["number"], 1);
    assert_eq!(checked["file"]["total"]["minorUnits"], "200");
    let sent = world.submit(12, &copy).await.unwrap();
    assert_eq!(world.file("state", &copy), "submitted");
    let order = sent["orderId"].as_str().unwrap().to_owned();
    both_approve(&world, 13, &order).await;
    assert_eq!(world.lines(&copy), "sending");
    assert_eq!(vault.said().containers.len(), 2);
}

// Verifies: BUS-042, BUS-045. Example: BUS-042/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_without_cover_waits_as_scheduled_and_says_so_once() {
    let (world, vault) = company().await;
    let (file, order) = submitted(&world, 1).await;
    vault.said().poor = true;
    both_approve(&world, 4, &order).await;
    let mut context = world.context();
    world.module.run_orders(&mut context).await.unwrap();
    assert_eq!(world.file("state", &file), "scheduled");
    assert_eq!(
        world.one(
            "SELECT count(*) FROM business.kit_outbox WHERE kind = 'business.fileNotCovered.v1'"
        ),
        "1"
    );
    let done = stop(&world, 6, &file).await.unwrap();
    assert_eq!(done["cancelled"], 3);
    assert_eq!(world.file("state", &file), "discarded");
    assert_eq!(world.order_state(&order), "withdrawn");
}

// Verifies: BUS-042.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_without_cover_ends_with_its_day_and_says_why() {
    let (world, vault) = company().await;
    let (file, order) = submitted(&world, 1).await;
    vault.said().poor = true;
    both_approve(&world, 4, &order).await;
    assert_eq!(world.file("state", &file), "scheduled");
    world.seed("UPDATE business.file SET execution_day = '2026-11-30';");
    let mut context = world.context();
    world.module.run_orders(&mut context).await.unwrap();
    assert_eq!(world.file("state", &file), "discarded");
    assert_eq!(world.order_state(&order), "withdrawn");
    // Cover that comes later sends nothing.
    vault.said().poor = false;
    world.module.run_orders(&mut context).await.unwrap();
    assert_eq!(vault.said().submits, 0);
    let again = world.does("CheckFile", 9, json!({ "fileId": file })).await;
    refused(again, "WLT-2165");
}

// Verifies: BUS-012, BUS-019.
#[tokio::test(flavor = "multi_thread")]
async fn stopping_and_repeating_keep_to_right_account_and_ceiling() {
    let (world, _) = company().await;
    let (file, order) = submitted(&world, 1).await;
    both_approve(&world, 4, &order).await;
    reports(&world, &file, &[(2, Failed), (3, Failed), (4, Failed)]).await;
    let outside = RIGHTS.replace(
        "\"allAccounts\":true",
        &format!("\"walletScope\":[\"{}\"]", id("wal", "h")),
    );
    let low = RIGHTS.replace(
        "\"allAccounts\":true",
        "\"allAccounts\":true,\"maxAmount\":{\"currencyCode\":\"XAF\",\"minorUnits\":\"299\"}",
    );
    for (key, rights) in [(10, "[]"), (20, &*outside), (30, &*low)] {
        world.seed(&format!(
            "UPDATE business.member SET rights = '{rights}' WHERE party_id = '{PERSON}';"
        ));
        refused(stop(&world, key, &file).await, "WLT-2150");
        let again = json!({ "fileId": file });
        refused(
            world.does("RepeatFailedLines", key + 1, again).await,
            "WLT-2150",
        );
    }
    assert_eq!(world.one("SELECT count(*) FROM business.file"), "1");
}

/// Calls until no boundary is new, each time in a task of its own that may die.
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn retried(world: &World, name: &'static str, key: u32, request: Value) -> Value {
    for _ in 0..40 {
        let (world, request) = (world.clone(), request.clone());
        let done = tokio::spawn(async move {
            let approval = if name == "StopFile" {
                caller(name).showing(&[Approval::Session])
            } else {
                caller(name)
            };
            world.ask(&approval, name, key, request).await
        });
        if let Ok(done) = done.await {
            return done.unwrap();
        }
    }
    panic!("{name} never ends");
}

// Verifies: BUS-044, BUS-045. A stop after every step: one effect, nothing half done.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_every_step_of_stopping_and_copying_has_one_effect() {
    let (world, vault) = company().await;
    let (file, order) = submitted(&world, 1).await;
    both_approve(&world, 4, &order).await;
    let mut watched = world.clone();
    let watch = Arc::new(Once::default());
    watched.module = world.module.clone().watched_by(Boundaries::watched(watch));
    vault.said().unsent = vec![3];
    let request = json!({ "fileId": file });
    let done = retried(&watched, "StopFile", 6, request.clone()).await;
    assert_eq!(done["cancelled"], 1);
    assert_eq!(world.lines(&file), "sending,cancelled,sending");
    reports(&world, &file, &[(2, Failed), (4, Failed)]).await;
    let made = retried(&watched, "RepeatFailedLines", 7, request).await;
    let copy = made["fileId"].clone();
    let checked = retried(&watched, "CheckFile", 8, json!({ "fileId": copy })).await;
    assert_eq!(checked["file"]["number"], 2);
    assert_eq!(world.one("SELECT count(*) FROM business.file"), "2");
    assert_eq!(world.one("SELECT count(*) FROM business.file_line"), "5");
}
