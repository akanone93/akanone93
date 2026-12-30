// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Exports, their delivery, the cash position and the alert floor.

use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use kit_contract::Approval;
use kit_flow::Boundaries;
use serde_json::{Value, json};

use crate::billing::shop;
use crate::billing_world::{invoice, money};
use crate::payments::Dies;
use crate::world::{World, caller, id, member};

fn export(wallet: &str) -> Value {
    json!({ "walletId": id("wal", wallet), "fromDate": "2026-01-01", "toDate": "2026-01-31",
        "format": "BUSINESS_EXPORT_FORMAT_CSV" })
}

fn delivery(address: &str) -> Value {
    json!({ "target": "BUSINESS_DELIVERY_TARGET_SFTP", "addressRef": address,
        "keyRef": "ref.key", "format": "BUSINESS_EXPORT_FORMAT_MT940", "daily": true })
}

async fn asks_for(world: &World, key: u32, address: &str) -> Result<Value, String> {
    let ask = caller("SetDelivery").showing(&[Approval::ApprovePlus]);
    world.ask(&ask, "SetDelivery", key, delivery(address)).await
}

async fn make(world: &World) -> usize {
    let mut context = world.context();
    world.module.make_exports(&mut context).await.unwrap()
}

async fn deliver(world: &World) -> usize {
    let mut context = world.context();
    world.module.deliver_due(&mut context).await.unwrap()
}

// Verifies: BUS-090, BUS-091.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_adds_up_is_stored_sealed_and_each_download_is_recorded() {
    let world = shop().await;
    let asked = world.does("RequestExport", 1, export("a")).await.unwrap();
    let get = json!({ "exportId": asked["exportId"] });
    let waiting = world.does("GetExport", 2, get.clone()).await.unwrap();
    assert!(waiting["export"].get("ready").is_none());
    world.billing.heard().wrong_sum = true;
    assert_eq!(make(&world).await, 0);
    world.billing.heard().wrong_sum = false;
    assert_eq!(make(&world).await, 1);
    let made = world.does("GetExport", 3, get.clone()).await.unwrap();
    assert_eq!(made["export"]["ready"], true);
    assert_eq!(made["export"]["part"]["head"]["mediaType"], "text/csv");
    assert!(made["export"]["part"]["content"].as_str().unwrap().len() > 20);
    let plain = "SELECT count(*) FROM business.export
        WHERE position('date,entry'::bytea IN content) > 0";
    assert_eq!(world.one(plain), "0");
    assert_eq!(world.one("SELECT count(*) FROM business.download"), "1");
    let by_hand = "UPDATE business.export SET content_hash = repeat('b', 64)";
    assert!(
        world
            .as_module(by_hand)
            .unwrap_err()
            .contains("permission denied")
    );
}

/// The page holds what the table holds: account, period, both balances and every booking.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_names_the_account_and_adds_up() {
    let world = shop().await;
    let mut ask = export("a");
    ask["format"] = json!("BUSINESS_EXPORT_FORMAT_PDF");
    let asked = world.does("RequestExport", 1, ask).await.unwrap();
    assert_eq!(make(&world).await, 1);
    let get = json!({ "exportId": asked["exportId"] });
    let made = world.does("GetExport", 2, get).await.unwrap();
    assert_eq!(
        made["export"]["part"]["head"]["mediaType"],
        "application/pdf"
    );
    let content: Value = serde_json::from_str(&world.billing.heard().last_document).unwrap();
    assert_eq!(content["account"], id("wal", "a"));
    assert_eq!(
        (&content["from"], &content["to"]),
        (&json!("2026-01-01"), &json!("2026-01-31"))
    );
    assert_eq!(
        (&content["opening"], &content["closing"]),
        (&json!("100"), &json!("150"))
    );
    let line = &content["lines"][0];
    assert_eq!(
        (&line["amount"], &line["balance"]),
        (&json!("50"), &json!("150"))
    );
}

// Verifies: BUS-002, BUS-019.
#[tokio::test(flavor = "multi_thread")]
async fn statements_keep_to_the_right_and_the_accounts() {
    let world = shop().await;
    let asked = world.does("RequestExport", 1, export("a")).await.unwrap();
    let get = json!({ "exportId": asked["exportId"] });
    world.seed("UPDATE business.member SET rights = '[]', administer = false;");
    let refused = Err("WLT-2150".to_owned());
    assert_eq!(world.does("RequestExport", 2, export("a")).await, refused);
    assert_eq!(world.does("GetExport", 3, get.clone()).await, refused);
    assert_eq!(world.does("ListDeliveries", 4, json!({})).await, refused);
    assert_eq!(world.does("GetPosition", 5, json!({})).await, refused);
    let floor = json!({ "alertFloor": money(5) });
    assert_eq!(world.does("SetAlertFloor", 6, floor).await, refused);
    assert_eq!(asks_for(&world, 7, "ref.address").await, refused);
    // Only the second account.
    let scoped = format!(
        r#"[{{"service":"BUSINESS_RIGHT_SERVICE_STATEMENTS","actions":["BUSINESS_ACTION_EXPORT"],"walletScope":["{}"]}}]"#,
        id("wal", "b")
    );
    world.seed(&format!("UPDATE business.member SET rights = '{scoped}';"));
    let unknown = Err("WLT-0004".to_owned());
    assert_eq!(world.does("RequestExport", 8, export("a")).await, unknown);
    assert_eq!(world.does("GetExport", 9, get).await, unknown);
    assert_eq!(world.does("RequestExport", 10, export("h")).await, unknown);
    // A position view of one account shows that one alone.
    let one = scoped
        .replace("STATEMENTS", "POSITION")
        .replace("ACTION_EXPORT", "ACTION_VIEW");
    world.seed(&format!("UPDATE business.member SET rights = '{one}';"));
    let seen = world.does("GetPosition", 11, json!({})).await.unwrap();
    assert_eq!(seen["wallets"].as_array().unwrap().len(), 1);
    assert_eq!(seen["wallets"][0]["walletId"], id("wal", "b"));
}

// Verifies: BUS-015, BUS-091.
#[tokio::test(flavor = "multi_thread")]
async fn a_delivery_needs_two_refuses_an_internal_address_and_skips_no_day() {
    let world = shop().await;
    let inside = asks_for(&world, 1, "ref.internal").await;
    assert_eq!(inside, Err("WLT-0002".to_owned()));
    let asked = asks_for(&world, 2, "ref.address").await.unwrap();
    assert_eq!(world.one("SELECT count(*) FROM business.delivery"), "0");
    let other = id("pty", "k");
    let decide = format!(
        "SELECT kit.open_cause('by-hand', sha256('a'), 'business.DecideChange', \
         '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
         SELECT business.decide_change('{}', '{}', '{other}', true, '{}');",
        id("biz", "a"),
        asked["changeId"].as_str().unwrap(),
        asked["contentHash"].as_str().unwrap()
    );
    world.db.psql("postgres", &[&decide]).unwrap();
    assert_eq!(world.one("SELECT count(*) FROM business.delivery"), "1");
    world.seed("UPDATE business.delivery SET since = current_date - 3;");
    world.billing.heard().refuses_files = true;
    assert_eq!(deliver(&world).await, 0);
    // Two accounts, three days each, none done; nothing to tell yet.
    let open = "SELECT concat_ws(' ', count(*), count(done_at), count(failing_since))
        FROM business.delivery_run";
    assert_eq!(world.one(open), "6 0 2");
    assert_eq!(world.billing.heard().told.len(), 0);
    world.seed(
        "UPDATE business.delivery_run SET failing_since = now() - interval '49 hours'
        WHERE failing_since IS NOT NULL;",
    );
    deliver(&world).await;
    deliver(&world).await;
    assert_eq!(world.billing.heard().told.len(), 2);
    world.billing.heard().refuses_files = false;
    assert_eq!(deliver(&world).await, 6);
    assert_eq!(world.one(open), "6 6 2");
    assert_eq!(deliver(&world).await, 0);
    assert_eq!(
        world.one("SELECT count(*) FROM business.download WHERE actor = 'system'"),
        "6"
    );
    let listed = world.does("ListDeliveries", 3, json!({})).await.unwrap();
    assert_eq!(listed["deliveries"][0]["lastResult"], "delivered");
}

// Verifies: BUS-093.
#[tokio::test(flavor = "multi_thread")]
async fn the_position_has_three_scenarios_and_warns_once_a_day() {
    let world = shop().await;
    let mut rows = invoice("a", 1, "sent", 1000);
    rows.push_str("UPDATE business.invoice SET due_date = current_date + 10;");
    rows.push_str(&member("a", &id("pty", "h"), "active", false));
    world.seed(&rows);
    world.billing.heard().planned = vec![(5, 9800)];
    let seen = world.does("GetPosition", 1, json!({})).await.unwrap();
    assert_eq!(seen["wallets"][0]["expectedIncome"], money(1000));
    assert_eq!(seen["points"].as_array().unwrap().len(), 270);
    let at = |place: usize| seen["points"][place]["balance"].clone();
    // Day 12 of two accounts: expected has the income, late and cautious not yet.
    assert_eq!(at(12), money(1400));
    assert_eq!(at(102), money(400));
    assert_eq!(at(192), money(400));
    let floor = json!({ "alertFloor": money(500) });
    world.does("SetAlertFloor", 2, floor).await.unwrap();
    let mut context = world.context();
    assert_eq!(world.module.warn_due(&mut context).await.unwrap(), 2);
    assert_eq!(world.module.warn_due(&mut context).await.unwrap(), 0);
}

#[derive(Clone, Copy, Debug)]
enum Flow {
    Export,
    Deliver,
    Warn,
}

async fn run(world: World, flow: Flow) {
    let mut context = world.context();
    match flow {
        Flow::Export => {
            make(&world).await;
        }
        Flow::Deliver => {
            deliver(&world).await;
        }
        Flow::Warn => {
            world.module.warn_due(&mut context).await.unwrap();
        }
    }
}

// Verifies: BUS-090, BUS-091, BUS-093.
#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn every_job_of_statements_survives_a_stop_at_every_step() {
    let account = id("biz", "a");
    for flow in [Flow::Export, Flow::Deliver, Flow::Warn] {
        for step in 0.. {
            let world = shop().await;
            world.does("RequestExport", 1, export("a")).await.unwrap();
            world.seed(&format!(
                "INSERT INTO business.delivery (account_id, target, id, address_ref, key_ref,
                    format, daily, since, cause_id)
                 VALUES ('{account}', 'sftp', gen_random_uuid(), 'a', 'k', 'csv', true,
                    current_date - 2, gen_random_uuid());
                 INSERT INTO business.floor (account_id, amount, currency, set_by, cause_id)
                 VALUES ('{account}', 20000, 'XAF', 'pty_01jv000000e00800000000000a',
                    gen_random_uuid());"
            ));
            let mortal = Arc::new(Dies {
                left: AtomicU32::new(step),
            });
            let mut watched = world.clone();
            watched.module = world.module.clone().watched_by(Boundaries::watched(mortal));
            if tokio::spawn(run(watched, flow)).await.is_ok() {
                assert!(step > 0, "{flow:?} has no boundary");
                break;
            }
            run(world.clone(), flow).await;
            let (question, wanted) = match flow {
                Flow::Export => ("SELECT count(content) FROM business.export", "1"),
                Flow::Deliver => (
                    "SELECT concat_ws(' ', count(*), count(done_at), (SELECT count(*)
                        FROM business.download)) FROM business.delivery_run",
                    "4 4 4",
                ),
                Flow::Warn => ("SELECT count(*) FROM business.warning", "2"),
            };
            assert_eq!(world.one(question), wanted, "{flow:?} at step {step}");
        }
    }
}
