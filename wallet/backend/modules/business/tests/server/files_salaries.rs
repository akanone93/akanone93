// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Salary files: who sees them, what `movement` is told of them, and the next one.

use business::BusinessLineState::Completed;
use kit_contract::Approval;
use serde_json::{Value, json};

use crate::asking::refused;
use crate::files::{RIGHTS, THREE, both_approve, company, sheet, upload};
use crate::world::{World, caller, id};

const SALARY: &str = r#"[{"service":"BUSINESS_RIGHT_SERVICE_SALARY","actions":["BUSINESS_ACTION_VIEW","BUSINESS_ACTION_CREATE","BUSINESS_ACTION_APPROVE"],"allAccounts":true}]"#;

fn set(world: &World, rights: &str) {
    world.seed(&format!("UPDATE business.member SET rights = '{rights}';"));
}

fn salaries(lines: &str) -> Value {
    let mut sent = upload(&sheet(lines), None);
    sent["kind"] = json!("BUSINESS_FILE_KIND_SALARIES");
    sent
}

async fn checked(world: &World, key: u32, lines: &str) -> String {
    let done = world.does("UploadFile", key, salaries(lines)).await;
    let file = done.unwrap()["fileId"].as_str().unwrap().to_owned();
    world
        .does("CheckFile", key + 1, json!({ "fileId": file }))
        .await
        .unwrap();
    file
}

/// Submits, approves and lets every line complete.
async fn paid(world: &World, key: u32, file: &str, rows: u32) {
    let sent = world.submit(key, file).await.unwrap();
    both_approve(world, key + 1, sent["orderId"].as_str().unwrap()).await;
    let mut context = world.context();
    for row in 2..2 + rows {
        let movement = id("mov", &row.to_string());
        world
            .module
            .line_reported(&mut context, file, row, Completed, &movement, None)
            .await
            .unwrap();
    }
}

async fn next(world: &World, key: u32, from: &str) -> Result<Value, String> {
    let request = json!({ "kind": "BUSINESS_FILE_KIND_SALARIES", "fromFileId": from,
        "format": "BUSINESS_FILE_FORMAT_TEMPLATE_CSV", "sourceWallet": id("wal", "a") });
    world.does("UploadFile", key, request).await
}

// Verifies: BUS-050. Example: BUS-050/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_salary_file_shows_others_its_number_and_total_only() {
    let (world, _) = company().await;
    set(&world, SALARY);
    let file = checked(&world, 1, THREE).await;
    let sent = world.submit(3, &file).await.unwrap();
    let order = sent["orderId"].as_str().unwrap().to_owned();
    let ask = json!({ "fileId": file });
    let full = world.does("GetFile", 4, ask.clone()).await.unwrap();
    assert_eq!(full["lines"].as_array().unwrap().len(), 3);
    let viewing = SALARY.replace(
        "[{",
        r#"[{"service":"BUSINESS_RIGHT_SERVICE_PAYMENTS","actions":["BUSINESS_ACTION_VIEW"],"allAccounts":true},{"#,
    );
    set(&world, &viewing);
    let asked = json!({ "orderId": order });
    let shown = world.does("GetOrder", 13, asked).await.unwrap();
    assert_eq!(shown["order"]["lineCount"], 3);
    // The right on payment files, also to approve them, shows no salary.
    set(&world, RIGHTS);
    let few = world.does("GetFile", 5, ask.clone()).await.unwrap();
    assert!(
        few.get("lines").is_none() && few.get("sums").is_none(),
        "{few}"
    );
    assert_eq!(few["file"]["number"], 3);
    assert_eq!(few["file"]["total"]["minorUnits"], "600");
    for key in ["feeTotal", "fileHash", "itemsHash", "warnings"] {
        assert!(few["file"].get(key).is_none_or(|v| v == 0), "{key}");
    }
    let listed = world.does("ListFiles", 6, json!({})).await.unwrap();
    assert!(listed["files"][0].get("fileHash").is_none());
    assert!(listed["files"][0].get("feeTotal").is_none());
    let vote = json!({ "orderId": order, "contentVersion": 1, "contentHash": "0".repeat(64),
        "decision": "BUSINESS_DECISION_DECLINE", "noteRef": "nte_01jv000000e00800000000000a" });
    refused(world.does("DecideApproval", 7, vote).await, "WLT-2150");
    refused(
        world.does("RepeatFailedLines", 8, ask.clone()).await,
        "WLT-2150",
    );
    refused(world.does("CheckFile", 9, ask.clone()).await, "WLT-2150");
    let stop = caller("StopFile").showing(&[Approval::Session]);
    refused(
        world.ask(&stop, "StopFile", 10, ask.clone()).await,
        "WLT-2150",
    );
    refused(
        world.does("UploadFile", 11, salaries(THREE)).await,
        "WLT-2150",
    );
    // No right at all: nothing, and the file does not exist.
    set(&world, "[]");
    refused(world.does("GetFile", 12, ask).await, "WLT-2150");
    assert_eq!(world.file("state", &file), "submitted");
}

// Verifies: BUS-051, BUS-052.
#[tokio::test(flavor = "multi_thread")]
async fn the_next_salary_file_comes_from_the_last_finished_one() {
    let (world, vault) = company().await;
    set(&world, SALARY);
    let file = checked(&world, 1, THREE).await;
    refused(next(&world, 3, &file).await, "WLT-2154");
    paid(&world, 4, &file, 3).await;
    assert!(vault.said().neutral);
    let event = world.one(
        "SELECT data::jsonb -> 'sums' FROM business.kit_outbox
         WHERE kind = 'business.bulkFinished.v1'",
    );
    assert!(event == "[]" || event.is_empty(), "{event}");
    // A receiver whose details have changed since is marked and not paid.
    world.seed(&format!(
        "UPDATE business.file_line SET target_hash = repeat('f', 64) WHERE row_no = 2
         AND file_id = '{file}';"
    ));
    let done = next(&world, 10, &file).await.unwrap();
    assert_eq!(next(&world, 10, &file).await.unwrap(), done);
    let copy = done["fileId"].as_str().unwrap().to_owned();
    let shown = world
        .does("CheckFile", 11, json!({ "fileId": copy }))
        .await
        .unwrap();
    assert_eq!(
        (
            shown["file"]["number"].as_u64(),
            shown["file"]["faulty"].as_u64()
        ),
        (Some(3), Some(1))
    );
    refused(world.submit(12, &copy).await, "WLT-2164");
}

// Verifies: BUS-052.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_without_a_wallet_is_invited_and_not_paid() {
    let (world, vault) = company().await;
    set(&world, SALARY);
    let file = checked(&world, 1, "a,A,100,XAF,r\nn,N,100,XAF,r\n").await;
    refused(world.submit(3, &file).await, "WLT-2164");
    // The stand-in names an account; the vault names a person by a party ID.
    let invite = json!({ "fileId": file, "row": 3, "invite": true });
    refused(
        world.does("CorrectLine", 4, invite.clone()).await,
        "WLT-0002",
    );
    world.seed(&format!(
        "UPDATE business.file_line SET target_id = '{}' WHERE row_no = 3 AND file_id = '{file}';",
        id("pty", "n")
    ));
    let done = world.does("CorrectLine", 5, invite.clone()).await.unwrap();
    assert_eq!(done["line"]["check"], "BUSINESS_LINE_CHECK_FAULTY");
    assert_eq!(vault.said().invited, 1);
    set(&world, &SALARY.replace("\"BUSINESS_ACTION_VIEW\",", ""));
    refused(world.does("CorrectLine", 6, invite).await, "WLT-2150");
    assert_eq!(world.one("SELECT count(*) FROM business.orders"), "0");
}
