// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Changes that meet at the same moment, and everybody who has no right asking for everything.

use std::collections::BTreeSet;
use std::sync::Arc;

use business::{CASES, OPERATIONS, Secrets};
use kit_contract::testing::{COMPANY, OTHER_PERSON, PERSON};
use kit_contract::{Approval, Operation};
use serde_json::{Value, json};

use crate::asking::refused;
use crate::files::{RIGHTS, approves, company as files_company, upload};
use crate::files_vault::Vault;
use crate::interface::situation;
use crate::orders::{decides, vote};
use crate::world::{TWO, World, caller, id, member, order, supplier, uuid};

const LIVE: &str = "SELECT count(*) FROM business.vote WHERE NOT discarded";

fn stricter() -> Value {
    json!({ "rules": [{ "version": 1, "requiredTotal": 3,
        "newSupplier": "BUSINESS_CHOICE_ANY", "file": "BUSINESS_CHOICE_ANY" }] })
}

async fn proposes_stricter(world: &World, key: u32) -> Value {
    let ask = caller("SetRules").showing(&[Approval::ApprovePlus]);
    world.ask(&ask, "SetRules", key, stricter()).await.unwrap()
}

// Verifies: BUS-021, BUS-022.
#[tokio::test(flavor = "multi_thread")]
async fn stricter_rules_at_the_moment_of_the_last_vote_never_release_with_too_few() {
    for round in 0..6 {
        let world = World::three().await;
        world.seed(&member("a", &id("pty", "k"), "active", true));
        let order = world.awaits("a", &id("pty", "h")).await.unwrap();
        decides(&world, false, 1, vote(&order, "APPROVE"))
            .await
            .unwrap();
        let change = proposes_stricter(&world, 2).await;
        let (voting, ruling) = (world.clone(), world.clone());
        let last = vote(&order, "APPROVE");
        let mut both = tokio::task::JoinSet::new();
        both.spawn(async move { (false, decides(&voting, true, 3, last).await) });
        both.spawn(async move { (true, ruling.second_approves(4, &change).await) });
        let mut voted = Err(String::new());
        for (ruled, done) in both.join_all().await {
            if ruled {
                done.unwrap();
            } else {
                voted = done;
            }
        }
        let released = world.others.said().engine.released.clone();
        match world.order_state(&order).as_str() {
            // The rules came first, or between the vote and the release: nothing left.
            "draft" => {
                assert!(released.is_empty(), "round {round}: {voted:?}");
                assert_eq!(world.one(LIVE), "0", "round {round}");
            }
            // The release had begun, with all that the rules of that moment asked for.
            "executing" => assert_eq!(released[0].1.len(), 2, "round {round}"),
            other => panic!("round {round}: {other}"),
        }
    }
}

// Verifies: BUS-021.
#[tokio::test(flavor = "multi_thread")]
async fn an_approved_order_that_has_not_left_returns_under_stricter_rules() {
    let world = World::three().await;
    world.seed(&order(1, &id("pty", "h"), "approved", TWO));
    let change = proposes_stricter(&world, 1).await;
    world.second_approves(2, &change).await.unwrap();
    assert_eq!(world.order_state(&uuid(1)), "draft");
    let release = format!("SELECT business.start_release('{}', current_date)", uuid(1));
    world.as_module(&release).unwrap();
    let begun = "SELECT release_started FROM business.orders";
    assert_eq!(world.one(begun), "f");
    let forged = world.as_module("UPDATE business.orders SET release_started = true");
    assert!(forged.unwrap_err().contains("permission denied"));
}

// Verifies: BUS-060, BUS-063.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_supplier_makes_a_returned_payment_one_to_a_new_receiver() {
    let world = World::three().await;
    world.seed(&supplier(1, "h", PERSON, "active"));
    let mut facts = business::Facts {
        organisation: crate::asking::party(COMPANY),
        creator: crate::asking::party(&id("pty", "h")),
        wallet: kit_ids::WalletId::parse(&id("wal", "a")).unwrap(),
        amount: kit_money::Money::new(kit_money::Currency::parse("XAF").unwrap(), 1000),
        movement_type: "payment_send".to_owned(),
        content_hash: "0".repeat(64),
        target: id("xac", "h"),
        deadline: None,
    };
    let content = id("mov", "a");
    facts.content_hash = "0".repeat(64);
    world
        .others
        .said()
        .engine
        .facts
        .insert(content.clone(), facts);
    let mut moved = world.context();
    world
        .module
        .awaits_approval(&mut moved, &content)
        .await
        .unwrap();
    let new = "SELECT new_supplier FROM business.orders";
    assert_eq!(world.one(new), "f");
    let order = world.one("SELECT id FROM business.orders");
    decides(&world, false, 1, vote(&order, "APPROVE"))
        .await
        .unwrap();
    let removal = json!({ "supplierId": uuid(1) });
    let ask = caller("RemoveSupplier").showing(&[Approval::Approve]);
    world.ask(&ask, "RemoveSupplier", 2, removal).await.unwrap();
    assert_eq!(world.order_state(&order), "draft");
    assert_eq!(world.one(LIVE), "0");
    world
        .module
        .awaits_approval(&mut moved, &content)
        .await
        .unwrap();
    assert_eq!(world.order_state(&order), "waiting");
    assert_eq!(world.one(new), "t");
    assert_eq!(world.others.said().engine.released.len(), 0);
}

// Verifies: BUS-041, BUS-063.
#[tokio::test(flavor = "multi_thread")]
async fn a_supplier_changed_after_the_approvals_stops_the_file() {
    let (world, vault) = files_company().await;
    let same = "61".repeat(32);
    world.seed(&format!(
        "{} UPDATE business.supplier SET details_hash = '{same}';",
        supplier(1, "a", PERSON, "active")
    ));
    let file = world.checked(1, "a,A,100,XAF,r\n").await.unwrap();
    let sent = world.submit(3, &file).await.unwrap();
    let order = sent["orderId"].as_str().unwrap().to_owned();
    vault.said().down = true;
    approves(&world, OTHER_PERSON, 4, &order).await;
    approves(&world, &id("pty", "h"), 5, &order).await;
    assert_eq!(world.order_state(&order), "approved");
    world.seed("UPDATE business.supplier SET state = 'removed';");
    // Also between the last look at the file and its release, whoever writes.
    let release = format!("SELECT business.start_release('{order}', current_date)");
    world.as_module(&release).unwrap();
    let begun = "SELECT release_started FROM business.orders";
    assert_eq!(world.one(begun), "f");
    vault.said().down = false;
    let mut context = world.context();
    world.module.run_orders(&mut context).await.unwrap();
    assert_eq!(world.file("state", &file), "checked");
    assert!(vault.said().containers.is_empty());
}

// Verifies: BUS-062.
#[tokio::test(flavor = "multi_thread")]
async fn a_line_to_a_supplier_with_other_details_shows_both_masked_values() {
    let (world, vault) = files_company().await;
    world.seed(&supplier(1, "a", PERSON, "active"));
    vault.said().shows = true;
    let file = world.checked(1, "a,A,100,XAF,r\n").await.unwrap();
    let shown = world
        .does("GetFile", 3, json!({ "fileId": file }))
        .await
        .unwrap();
    let line = &shown["lines"][0];
    assert_eq!(line["check"], "BUSINESS_LINE_CHECK_FAULTY");
    let warning = &line["supplierWarning"];
    assert_eq!(warning["savedMasked"], "****1234");
    assert_eq!(warning["givenMasked"], "****9999");
    assert!(warning["changedAt"].is_string(), "{line}");
    refused(world.submit(4, &file).await, "WLT-2164");
}

// Verifies: BUS-120.
#[tokio::test(flavor = "multi_thread")]
async fn no_order_slips_past_a_closing_that_runs_at_the_same_moment() {
    let world = World::three().await;
    world.seed(&format!(
        "UPDATE business.account SET owner_ids = '{{{PERSON}}}';"
    ));
    for round in 0..25_u32 {
        let content = id(
            "mov",
            &char::from(b'a' + u8::try_from(round % 8).unwrap()).to_string(),
        )
        .replace("00000000000", &format!("000000000{round:02}"));
        let creates = format!(
            "SELECT business.create_order(jsonb_build_object('id', gen_random_uuid(),
                'account', '{}', 'creator', '{PERSON}', 'kind', 'payment', 'service',
                'payments', 'content_id', '{content}', 'wallet', '{}', 'amount', '1000',
                'currency', 'XAF', 'new_supplier', false, 'hash', repeat('0', 64),
                'urgent', false, 'lifetime', '3600'))",
            id("biz", "a"),
            id("wal", "a")
        );
        let closes = format!(
            "SELECT business.start_closure('{}', '{PERSON}')",
            id("biz", "a")
        );
        let (first, second) = (world.clone(), world.clone());
        let first = tokio::task::spawn_blocking(move || first.as_module(&creates));
        let second = tokio::task::spawn_blocking(move || second.as_module(&closes));
        let made = first.await.unwrap();
        second.await.unwrap().unwrap();
        if let Err(refusal) = made {
            assert!(refusal.contains("WC003"), "round {round}: {refusal}");
        }
        let both = "SELECT count(*) FROM business.account a JOIN business.orders o
             ON o.account_id = a.id WHERE a.state = 'closing'
             AND o.state IN ('waiting', 'approved', 'executing')";
        assert_eq!(world.one(both), "0", "round {round}");
        world.seed(
            "UPDATE business.account SET state = 'active';
             UPDATE business.orders SET state = 'withdrawn';",
        );
    }
}

// Verifies: BUS-100, BUS-101, BUS-120.
#[tokio::test(flavor = "multi_thread")]
async fn software_of_a_company_that_does_not_act_pays_nothing() {
    let world = World::three().await;
    let party = world.software(1, "A").await;
    let done = world.api_pays(&party, 10, 100).await.unwrap();
    let order = json!({ "orderId": done["orderId"] });
    for (key, state) in (20..).step_by(10).zip(["suspended", "closing", "closed"]) {
        let by = if state == "suspended" {
            "'staff'"
        } else {
            "NULL"
        };
        world.seed(&format!(
            "UPDATE business.account SET state = '{state}', suspended_by = {by};"
        ));
        // A closed company does not exist any more for the call.
        let code = if state == "closed" {
            "WLT-0005"
        } else {
            "WLT-2181"
        };
        refused(world.api_pays(&party, key, 100).await, code);
        let status = world.software_asks(&party, key + 1, order.clone()).await;
        assert_eq!(status.is_ok(), state != "closed", "{state}: {status:?}");
    }
    assert_eq!(world.one("SELECT count(*) FROM business.orders"), "1");
}

// Verifies: BUS-100.
#[tokio::test(flavor = "multi_thread")]
async fn a_signed_call_repeated_or_changed_at_once_has_one_effect() {
    let world = World::three().await;
    let party = world.software(1, "A").await;
    let at = world.now(0);
    let mut calls = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let world = world.clone();
        calls.spawn(async move { world.signs("A", "192.0.2.7", at, "one").await });
    }
    let taken = calls.join_all().await.into_iter().flatten().count();
    assert_eq!(taken, 1);
    assert_eq!(
        world.one("SELECT count(*) FROM business.software_call"),
        "1"
    );
    let mut payments = tokio::task::JoinSet::new();
    for units in [4000, 4000, 3000, 3000] {
        let (world, party) = (world.clone(), party.clone());
        payments.spawn(async move { world.api_pays(&party, 11, units).await });
    }
    let done = payments.join_all().await;
    let kept: BTreeSet<String> = done
        .iter()
        .flatten()
        .map(|answer| answer["orderId"].to_string())
        .collect();
    assert_eq!(kept.len(), 1, "{done:?}");
    assert_eq!(world.one("SELECT count(*) FROM business.orders"), "1");
}

/// Every operation that a right of §10.2 opens to a user of a company, and that asks for
/// more than being a user.
fn of_the_company() -> Vec<&'static Operation> {
    let asks = |o: &&Operation| {
        o.of_others()
            .any(|n| n.starts_with("company.") && n != "company.user")
    };
    OPERATIONS.iter().filter(asks).collect()
}

/// The operations whose object or request names an amount.
const WITH_MONEY: [&str; 11] = [
    "AddMandate",
    "ConfirmMandate",
    "PreparePayment",
    "DecideApproval",
    "WithdrawOrder",
    "CreateInvoice",
    "ChangeInvoice",
    "CreateCreditNote",
    "CreateCollection",
    "ChangeCollection",
    "SubmitFile",
];

/// Every service and action, narrowed by `limit`.
fn narrowed(limit: &str) -> String {
    let all = [
        ("PAYMENTS", "\"VIEW\",\"CREATE\",\"APPROVE\""),
        ("FILES", "\"VIEW\",\"CREATE\",\"APPROVE\""),
        ("SUPPLIERS", "\"VIEW\",\"CREATE\",\"APPROVE\""),
        ("INVOICES", "\"VIEW\",\"CREATE\""),
        ("COLLECTIONS", "\"VIEW\",\"CREATE\""),
        ("STATEMENTS", "\"VIEW\",\"EXPORT\""),
        ("POSITION", "\"VIEW\""),
    ];
    let rights: Vec<String> = all
        .iter()
        .map(|(service, actions)| {
            let actions: Vec<String> = actions
                .split(',')
                .map(|a| format!("\"BUSINESS_ACTION_{}\"", a.trim_matches('"')))
                .collect();
            format!(
                "{{\"service\":\"BUSINESS_RIGHT_SERVICE_{service}\",\"actions\":[{}],{limit}}}",
                actions.join(",")
            )
        })
        .collect();
    format!("[{}]", rights.join(","))
}

/// The sample of this operation in its own situation, asked by a user with these rights only.
async fn asks_with(operation: &Operation, rights: &str) -> (Result<Value, String>, bool) {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let case = cases
        .iter()
        .find(|c| c["operation"] == operation.name && c.get("answer").is_some())
        .unwrap();
    let mut world = situation(case["given"].as_str().unwrap_or_default()).await;
    let keys = Arc::new(Secrets::new(&[1; 32], &[2; 32]).unwrap());
    if !operation.name.contains("Mandate") {
        world.module = world.module.with_files(Arc::new(Vault::default()), keys);
    }
    let mut request = case["request"].clone();
    let person = format!(
        "WHERE party_id = '{PERSON}' AND account_id = '{}'",
        id("biz", "a")
    );
    if request.get("fileId").is_some() {
        world.seed(&format!("UPDATE business.member SET rights = '{RIGHTS}';"));
        let file = world.checked(900, "a,A,100,XAF,r\n").await.unwrap();
        request["fileId"] = json!(file);
    }
    world.seed(&format!(
        "UPDATE business.member SET administer = false, rights = '{rights}' {person};
         UPDATE business.account SET owner_ids = '{{{}}}' WHERE id = '{}';",
        id("pty", "w"),
        id("biz", "a")
    ));
    // Samples that no reader of the input takes are made whole, so that the right is asked.
    match operation.name {
        "UploadFile" => request = upload("a,A,100,XAF,r\n", None),
        "CorrectLine" => {
            request = json!({ "fileId": request["fileId"], "row": 1, "leaveOut": true,
                "noteRef": id("nte", "a") });
        }
        "GetFile" => request = json!({ "fileId": request["fileId"] }),
        _ => {}
    }
    if rights.contains("maxAmount") {
        dearer(&mut request);
    }
    let access = operation.access.first().unwrap();
    let ask = caller(operation.name).showing(access.needs);
    let before = world.changes();
    let done = world.ask(&ask, operation.name, 1, request).await;
    (done, world.changes() == before)
}

/// Every amount of the request, above the ceiling of the test.
fn dearer(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (name, field) in fields {
                if name == "minorUnits" || name == "quantityMilli" {
                    *field = json!("1000");
                } else {
                    dearer(field);
                }
            }
        }
        Value::Array(all) => all.iter_mut().for_each(dearer),
        _ => {}
    }
}

/// `WLT-2181` is the code of company software outside its rights (`BUS-101`).
fn closed(name: &str, done: &Result<Value, String>) -> bool {
    let software = |code: &str| name.starts_with("Api") && code == "WLT-2181";
    matches!(done, Err(code) if code == "WLT-2150" || code == "WLT-0004" || software(code))
}

/// Whether the answer holds nothing but the time and empty lists and totals.
fn shows_nothing(answer: &Value) -> bool {
    let text = answer.to_string();
    ![
        "wal_01jv000000e00800000000000a",
        "mov_",
        "blk_",
        "\"orderId\"",
        "\"invoiceId\"",
    ]
    .iter()
    .any(|mark| text.contains(mark))
}

// Verifies: BUS-012, BUS-019, BUS-026.
// Example: BUS-019/a.
#[tokio::test(flavor = "multi_thread")]
async fn every_operation_of_a_company_is_closed_without_right_account_and_ceiling() {
    let elsewhere = narrowed(&format!("\"walletScope\":[\"{}\"]", id("wal", "c")));
    let low = narrowed(
        "\"allAccounts\":true,\"maxAmount\":{\"currencyCode\":\"XAF\",\"minorUnits\":\"1\"}",
    );
    let operations = of_the_company();
    assert!(operations.len() > 50, "{}", operations.len());
    let mut found = Vec::new();
    for operation in operations {
        let name = operation.name;
        let (done, unchanged) = asks_with(operation, "[]").await;
        if !closed(name, &done) || !unchanged {
            found.push(format!("{name} without a right: {done:?}"));
        }
        // Suppliers and mandates belong to the company, not to one account. The account that a
        // charge is for is asked when the charge is uploaded.
        let by_account = !name.contains("Supplier")
            && !name.contains("Mandate")
            && operation
                .of_others()
                .all(|n| n != "company.manage" && n != "company.owner");
        if by_account {
            let (done, unchanged) = asks_with(operation, &elsewhere).await;
            let empty = done.as_ref().is_ok_and(shows_nothing) && unchanged;
            if !closed(name, &done) && !empty {
                found.push(format!("{name} on another account: {done:?}"));
            }
        }
        if WITH_MONEY.contains(&name) {
            let (done, unchanged) = asks_with(operation, &low).await;
            if !closed(name, &done) || !unchanged {
                found.push(format!("{name} above the ceiling: {done:?}"));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}
