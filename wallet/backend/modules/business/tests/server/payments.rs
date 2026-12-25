// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments that name an item, matching by hand, returns, reminders, collections and the stops
//! of every flow.

use core::panic::Location;
use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use business::TaxRule;
use kit_flow::{Boundaries, Boundary, Watch};
use kit_ids::MovementId;
use serde_json::{Value, json};

use crate::billing::shop;
use crate::billing_world::{collection, incoming, invoice, money, unmatched};
use crate::world::{World, id, uuid};

async fn arrives(world: &World, end: &str, units: i64, reference: &str) {
    let movement = id("mov", end);
    let money = incoming(units, reference);
    world
        .billing
        .heard()
        .payments
        .insert(movement.clone(), money);
    changed(world, &movement).await;
}

async fn changed(world: &World, movement: &str) {
    let movement = MovementId::parse(movement).unwrap();
    let mut context = world.context();
    world
        .module
        .payment_changed(&mut context, movement)
        .await
        .unwrap();
}

fn sent_at(end: &str) -> String {
    format!("SELECT concat_ws(' ', state, paid) FROM business.invoice WHERE id = '{end}'")
}

// Verifies: BUS-073, BUS-074.
// Example: BUS-073/a, BUS-074/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_counts_once_keeps_the_excess_and_a_return_opens_it_again() {
    let world = shop().await;
    world.seed(&invoice("a", 1, "sent", 1000));
    let bill = id("inv", "a");
    arrives(&world, "a", 400, "000000000001").await;
    changed(&world, &id("mov", "a")).await;
    assert_eq!(world.one(&sent_at(&bill)), "partly_paid 400");
    let told = "SELECT count(*) FROM business.kit_outbox";
    let events = world.one(told);
    changed(&world, &id("mov", "a")).await;
    assert_eq!(world.one(told), events);
    // The reference of another item, a wrong one and another currency claim nothing.
    arrives(&world, "k", 600, "000000000009").await;
    let mut other = incoming(600, "000000000001");
    other.amount = kit_money::Money::new(kit_money::Currency::parse("ETB").unwrap(), 600);
    world.billing.heard().payments.insert(id("mov", "h"), other);
    changed(&world, &id("mov", "h")).await;
    assert_eq!(world.one(&sent_at(&bill)), "partly_paid 400");
    arrives(&world, "m", 700, "000000000001").await;
    assert_eq!(world.one(&sent_at(&bill)), "paid 1100");
    let view = world
        .does("GetInvoice", 1, json!({ "invoiceId": bill }))
        .await;
    assert_eq!(view.unwrap()["invoice"]["paid"], money(1100));
    // The engine reports the second as reversed: the amount is open again, once.
    let back = id("mov", "m");
    world
        .billing
        .heard()
        .payments
        .get_mut(&back)
        .unwrap()
        .returned = Some("reversed".to_owned());
    changed(&world, &back).await;
    changed(&world, &back).await;
    assert_eq!(world.one(&sent_at(&bill)), "partly_paid 400");
}

// Verifies: BUS-073, BUS-075.
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_is_matched_by_hand_once_with_who_did_it() {
    let world = shop().await;
    let mut rows = invoice("a", 1, "sent", 1000);
    rows.push_str(&invoice("h", 2, "sent", 500));
    rows.push_str(&unmatched("a", 500));
    world.seed(&rows);
    let list = world.does("ListUnmatched", 1, json!({})).await.unwrap();
    assert_eq!(list["payments"][0]["closeItems"], json!([id("inv", "h")]));
    let ask =
        |invoice: &str| json!({ "invoiceId": id("inv", invoice), "movementId": id("mov", "a") });
    let (first, second) = tokio::join!(
        world.does("MatchPayment", 2, ask("a")),
        world.does("MatchPayment", 3, ask("h")),
    );
    assert!(first.is_ok() != second.is_ok(), "{first:?} {second:?}");
    let total = "SELECT sum(paid)::text FROM business.invoice";
    assert_eq!(world.one(total), "500");
    assert!(
        world
            .one("SELECT matched_by FROM business.payment")
            .starts_with("pty_")
    );
    // The module cannot write a paid sum, and no guard is left out for the administrator.
    let by_hand = "UPDATE business.invoice SET paid = 1000, state = 'paid'";
    assert!(
        world
            .as_module(by_hand)
            .unwrap_err()
            .contains("permission denied")
    );
    let invented = format!(
        "SELECT kit.open_cause('by-hand', sha256('a'), 'business.AddUser', \
         '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL); {by_hand};"
    );
    let guarded = world.db.psql("postgres", &[&invented]).unwrap_err();
    assert!(guarded.contains("paid is what was received"), "{guarded}");
}

// Verifies: BUS-077, BUS-082.
#[tokio::test(flavor = "multi_thread")]
async fn a_reminder_goes_once_a_day_to_open_items_only() {
    let world = shop().await;
    let mut rows = invoice("a", 1, "sent", 1000);
    rows.push_str(&invoice("h", 2, "sent", 1000));
    rows.push_str(&collection(1, "a"));
    rows.push_str(&collection(2, "k"));
    rows.push_str(
        "UPDATE business.invoice SET due_date = current_date - 40;
         UPDATE business.collection SET due_date = current_date - 40;",
    );
    world.seed(&rows);
    let cancel = json!({ "invoiceId": id("inv", "h") });
    world.does("CancelInvoice", 1, cancel).await.unwrap();
    arrives(&world, "a", 1000, "C00000000002").await;
    let mut context = world.context();
    assert_eq!(world.module.remind_due(&mut context).await.unwrap(), 2);
    assert_eq!(world.module.remind_due(&mut context).await.unwrap(), 0);
    let notices = world.billing.heard().notices.clone();
    let told: Vec<(&str, &str)> = notices
        .iter()
        .map(|n| (n.payer.as_str(), n.reference.as_str()))
        .collect();
    let payer = id("xac", "a");
    assert_eq!(told.len(), 2);
    assert!(told.contains(&(payer.as_str(), "000000000001")));
    assert!(told.contains(&(payer.as_str(), "C00000000001")));
    let listed = world.does("ListInvoices", 2, json!({})).await.unwrap();
    assert_eq!(listed["aging"], json!(["0", "1000", "0", "0"]));
}

fn payers(entries: &[(&str, i64)]) -> Value {
    let list: Vec<Value> = entries
        .iter()
        .map(|(payer, units)| json!({ "payerRef": id("xac", payer), "amount": money(*units) }))
        .collect();
    json!({ "titleRef": id("nte", "a"), "dueDate": "2999-01-01", "payers": list })
}

// Verifies: BUS-080, BUS-081, BUS-082, BUS-083.
#[tokio::test(flavor = "multi_thread")]
async fn a_collection_books_to_its_payer_only_and_keeps_who_paid() {
    let world = shop().await;
    let made = world
        .does("CreateCollection", 1, payers(&[("a", 1000), ("k", 2000)]))
        .await
        .unwrap();
    let name = made["collection"]["collectionId"]
        .as_str()
        .unwrap()
        .to_owned();
    let get = json!({ "collectionId": name });
    let page = world.does("GetCollection", 2, get.clone()).await.unwrap();
    let first = page["payers"][0]["reference"].as_str().unwrap().to_owned();
    arrives(&world, "a", 1200, &first).await;
    changed(&world, &id("mov", "a")).await;
    let page = world.does("GetCollection", 3, get.clone()).await.unwrap();
    assert_eq!(page["payers"][0]["paid"], money(1200));
    assert_eq!(page["collection"]["paidCount"], 1);
    assert_eq!(page["collection"]["openSum"], money(2000));
    let change = |entry: Value| json!({ "collectionId": name, "payers": [entry] });
    let removal = json!({ "line": 1, "payerRef": id("xac", "a"), "remove": true,
        "amount": money(1000) });
    let got = world.does("ChangeCollection", 4, change(removal)).await;
    assert_eq!(got, Err("WLT-2175".to_owned()));
    let less = json!({ "line": 2, "payerRef": id("xac", "k"), "amount": money(1500) });
    world
        .does("ChangeCollection", 5, change(less))
        .await
        .unwrap();
    let more = json!({ "payerRef": id("xac", "h"), "amount": money(100) });
    world
        .does("ChangeCollection", 6, change(more))
        .await
        .unwrap();
    assert_eq!(
        world.one("SELECT string_agg(amount::text, ' ' ORDER BY line) FROM business.line"),
        "1000 1500 100"
    );
    let mut context = world.context();
    world.module.remind_due(&mut context).await.unwrap();
    assert_eq!(world.billing.heard().notices.len(), 1);
    let cancel = json!({ "collectionId": name, "cancel": true });
    assert_eq!(
        world.does("CloseCollection", 7, cancel).await,
        Err("WLT-2175".to_owned())
    );
    let close = json!({ "collectionId": name });
    world.does("CloseCollection", 8, close).await.unwrap();
    let by_hand = "UPDATE business.line SET removed = true, paid = 0";
    assert!(
        world
            .as_module(by_hand)
            .unwrap_err()
            .contains("permission denied")
    );
}

// Verifies: BUS-002, BUS-019, BUS-004.
#[tokio::test(flavor = "multi_thread")]
async fn collections_keep_to_the_right_the_accounts_and_the_ceiling() {
    let world = shop().await;
    world.seed(&collection(1, "a"));
    let name = uuid(1);
    let all = || {
        let change = json!({ "collectionId": name, "payers": [{ "line": 1,
            "payerRef": id("xac", "a"), "amount": money(5) }] });
        [
            ("CreateCollection", payers(&[("a", 10)])),
            ("ChangeCollection", change),
            ("CloseCollection", json!({ "collectionId": name })),
            ("GetCollection", json!({ "collectionId": name })),
            ("ListCollections", json!({})),
        ]
    };
    let rights = |json: &str| {
        world.seed(&format!("UPDATE business.member SET rights = '{json}';"));
    };
    let held = r#"[{"service":"BUSINESS_RIGHT_SERVICE_COLLECTIONS","actions":["BUSINESS_ACTION_VIEW","BUSINESS_ACTION_CREATE"],"allAccounts":true}]"#;
    rights("[]");
    for (key, (operation, request)) in (1..).zip(all()) {
        let got = world.does(operation, key, request).await;
        assert_eq!(got, Err("WLT-2150".to_owned()), "{operation}");
    }
    let scoped = format!(r#""walletScope":["{}"]"#, id("wal", "b"));
    rights(&held.replace(r#""allAccounts":true"#, &scoped));
    for (key, (operation, request)) in (10..).zip(all()).skip(1) {
        let got = world.does(operation, key, request).await;
        if operation == "ListCollections" {
            assert!(!got.unwrap().to_string().contains(&name));
        } else {
            assert_eq!(got, Err("WLT-0004".to_owned()), "{operation}");
        }
    }
    let low = r#""allAccounts":true,"maxAmount":{"currencyCode":"XAF","minorUnits":"9"}"#;
    rights(&held.replace(r#""allAccounts":true"#, low));
    for (key, (operation, request)) in (20..).zip(all()).take(3) {
        let got = world.does(operation, key, request).await;
        assert_eq!(got, Err("WLT-2150".to_owned()), "{operation}");
    }
    assert_eq!(world.one("SELECT state FROM business.collection"), "open");
}

pub(crate) struct Dies {
    pub(crate) left: AtomicU32,
}

impl Watch for Dies {
    fn reached(&self, boundary: Boundary, _: &'static Location<'static>) {
        let left = self.left.fetch_sub(1, Ordering::SeqCst);
        assert!(left != 0, "the program dies at {boundary:?}");
    }
}

#[derive(Clone, Copy, Debug)]
enum Flow {
    Send,
    Cancel,
    Credit,
    Money,
    Remind,
}

async fn run(world: World, flow: Flow) {
    let invoice = id("inv", "a");
    let request = json!({ "invoiceId": invoice });
    match flow {
        Flow::Send => {
            world.does("SendInvoice", 1, request).await.unwrap();
        }
        Flow::Cancel => {
            world.does("CancelInvoice", 1, request).await.unwrap();
        }
        Flow::Credit => {
            let request = json!({ "invoiceId": invoice, "amount": money(10) });
            world.does("CreateCreditNote", 1, request).await.unwrap();
        }
        Flow::Money => arrives(&world, "a", 1000, "000000000001").await,
        Flow::Remind => {
            let mut context = world.context();
            world.module.remind_due(&mut context).await.unwrap();
        }
    }
    // What the authority did not get stays for the worker.
    let mut context = world.context();
    world.module.register_due(&mut context).await.unwrap();
}

fn end_of(flow: Flow) -> (&'static str, &'static str) {
    let note = "SELECT concat_ws(' ', count(*), min(registration),
        (SELECT concat_ws(' ', state, credited) FROM business.invoice))
        FROM business.credit_note";
    match flow {
        Flow::Send => (
            "SELECT concat_ws(' ', state, number, registration,
                (SELECT last FROM business.series)) FROM business.invoice",
            "sent 1 done 1",
        ),
        Flow::Cancel => (note, "1 done cancelled 1000"),
        Flow::Credit => (note, "1 done sent 10"),
        Flow::Money => (
            "SELECT concat_ws(' ', state, paid, (SELECT count(*) FROM business.payment))
             FROM business.invoice",
            "paid 1000 1",
        ),
        Flow::Remind => (
            "SELECT concat_ws(' ', count(*), bool_and(done),
                (SELECT reminders_sent FROM business.invoice)) FROM business.notice",
            "1 t 1",
        ),
    }
}

// Verifies: BUS-070, BUS-071, BUS-073, BUS-077, BUS-086.
#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn every_flow_of_invoices_survives_a_stop_at_every_step() {
    for flow in [
        Flow::Send,
        Flow::Cancel,
        Flow::Credit,
        Flow::Money,
        Flow::Remind,
    ] {
        for step in 0.. {
            let world = shop().await;
            world.billing.heard().rule = Some(TaxRule::Before);
            let state = if matches!(flow, Flow::Send) {
                "draft"
            } else {
                "sent"
            };
            let mut rows = invoice("a", 1, state, 1000);
            if matches!(flow, Flow::Remind) {
                rows.push_str("UPDATE business.invoice SET due_date = current_date - 5;");
            }
            world.seed(&rows);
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
            let (question, wanted) = end_of(flow);
            assert_eq!(world.one(question), wanted, "{flow:?} at step {step}");
        }
    }
}
