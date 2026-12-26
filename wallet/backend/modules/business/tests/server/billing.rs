// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Invoices: numbers, the fixed sent document, credit notes, links and rights.

use std::fmt::Write;

use kit_contract::testing::COMPANY;
use serde_json::{Value, json};

use crate::billing_world::{invoice, money};
use crate::world::{World, company, id, member};
use kit_contract::testing::PERSON;

pub(crate) const INVOICE_RIGHTS: &str = r#"[{"service":"BUSINESS_RIGHT_SERVICE_INVOICES","actions":["BUSINESS_ACTION_VIEW","BUSINESS_ACTION_CREATE"],"allAccounts":true}]"#;

/// A company whose signed-in person holds every right, with two accounts.
pub(crate) async fn shop() -> World {
    let world = World::empty().await;
    let mut rows = company("a", COMPANY, "team", &[PERSON]);
    write!(
        rows,
        "UPDATE business.account SET wallet_ids = '{{{},{}}}';",
        id("wal", "a"),
        id("wal", "b")
    )
    .unwrap();
    rows.push_str(&member("a", &id("pty", "k"), "active", true));
    world.seed(&rows);
    world
}

fn draft(units: i64) -> Value {
    json!({ "customerRef": id("xac", "a"), "dueDate": "2999-01-01", "lines": [{
        "descriptionRef": id("nte", "a"), "quantityMilli": "1000", "unitPrice": money(units),
        "tax": { "value": 150_000 } }] })
}

async fn create(world: &World, key: u32, units: i64) -> String {
    let made = world
        .does("CreateInvoice", key, draft(units))
        .await
        .unwrap();
    made["invoice"]["invoiceId"].as_str().unwrap().to_owned()
}

async fn send(world: &World, key: u32, invoice: &str) -> Result<Value, String> {
    let request = json!({ "invoiceId": invoice });
    world.does("SendInvoice", key, request).await
}

async fn open(world: &World, token: &Value) -> Result<Value, String> {
    world
        .does("OpenInvoice", 900, json!({ "linkToken": token }))
        .await
}

// Verifies: BUS-070.
// Example: BUS-070/a.
#[tokio::test(flavor = "multi_thread")]
async fn invoices_sent_at_once_have_numbers_without_gap_or_double() {
    let world = shop().await;
    let mut ids = Vec::new();
    for key in 0..6 {
        ids.push(create(&world, key, 100).await);
    }
    #[expect(clippy::disallowed_methods, reason = "each sends in a task of its own")]
    let sends = ids
        .iter()
        .zip(10..)
        .map(|(invoice, key)| {
            let (world, invoice) = (world.clone(), invoice.clone());
            tokio::task::spawn(async move { send(&world, key, &invoice).await.unwrap() })
        })
        .collect::<Vec<_>>();
    for done in sends {
        done.await.unwrap();
    }
    // A repeat takes no further number and gives the same link.
    let first = send(&world, 10, &ids[0]).await.unwrap();
    let again = send(&world, 10, &ids[0]).await.unwrap();
    assert_eq!(first["linkToken"], again["linkToken"]);
    assert_eq!(
        world.one("SELECT string_agg(number::text, ' ' ORDER BY number) FROM business.invoice"),
        "1 2 3 4 5 6"
    );
    let gap = world.as_module("UPDATE business.series SET last = last + 2 WHERE kind = 'invoice'");
    assert!(gap.unwrap_err().contains("permission denied"));
}

// Verifies: BUS-070, BUS-071, BUS-075.
#[tokio::test(flavor = "multi_thread")]
async fn a_draft_changes_and_a_sent_invoice_does_not() {
    let world = shop().await;
    let invoice = create(&world, 1, 1000).await;
    let change = json!({ "invoiceId": invoice, "lines": draft(2000)["lines"] });
    let changed = world.does("ChangeInvoice", 2, change.clone()).await;
    assert_eq!(changed.unwrap()["invoice"]["gross"], money(2300));
    send(&world, 3, &invoice).await.unwrap();
    let after = world.does("ChangeInvoice", 4, change).await;
    assert_eq!(after, Err("WLT-2176".to_owned()));
    let by_hand = format!("UPDATE business.invoice SET gross = 1 WHERE id = '{invoice}'");
    assert!(
        world
            .as_module(&by_hand)
            .unwrap_err()
            .contains("permission denied")
    );
    let guarded = world.db.psql("postgres", &[&by_hand]).unwrap_err();
    assert!(guarded.contains("a sent invoice is fixed") || guarded.contains("cause"));
    for table in ["payment", "line", "credit_note", "reference"] {
        let statement = format!("DELETE FROM business.{table}");
        let refused = world.as_module(&statement).unwrap_err();
        assert!(refused.contains("permission denied"), "{table}: {refused}");
    }
}

// Verifies: BUS-071.
#[tokio::test(flavor = "multi_thread")]
async fn a_credit_note_never_exceeds_the_invoice() {
    let world = shop().await;
    let invoice = create(&world, 1, 1000).await;
    send(&world, 2, &invoice).await.unwrap();
    let note = |units| json!({ "invoiceId": invoice, "amount": money(units) });
    let above = world.does("CreateCreditNote", 3, note(1151)).await;
    assert_eq!(above, Err("WLT-2177".to_owned()));
    let part = world.does("CreateCreditNote", 4, note(150)).await.unwrap();
    assert_eq!(part["creditNote"]["number"], 1);
    let again = world.does("CreateCreditNote", 4, note(150)).await.unwrap();
    assert_eq!(part, again);
    let rest = world.does("CreateCreditNote", 5, note(1001)).await;
    assert_eq!(rest, Err("WLT-2177".to_owned()));
    let cancel = json!({ "invoiceId": invoice });
    let done = world
        .does("CancelInvoice", 6, cancel.clone())
        .await
        .unwrap();
    assert_eq!(done["state"], "BUSINESS_INVOICE_STATE_CANCELLED");
    assert_eq!(world.invoice_of(&invoice), "cancelled 0 1150");
    assert_eq!(world.does("CancelInvoice", 6, cancel).await.unwrap(), done);
    assert_eq!(
        world.one("SELECT string_agg(number::text, ' ' ORDER BY number) FROM business.credit_note"),
        "1 2"
    );
}

// Verifies: BUS-072, BUS-076.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_opens_its_invoice_and_every_other_token_looks_the_same() {
    let world = shop().await;
    let invoice = create(&world, 1, 1000).await;
    let first = send(&world, 2, &invoice).await.unwrap();
    let token = first["linkToken"].clone();
    assert_eq!(token.as_str().unwrap().len(), 64);
    let seen = open(&world, &token).await.unwrap();
    assert_eq!(seen["invoice"]["state"], "BUSINESS_INVOICE_STATE_SEEN");
    assert_eq!(seen["invoice"]["open"], money(1150));
    let kept = world.one("SELECT string_agg(answer, '') FROM business.request");
    assert!(!kept.contains(token.as_str().unwrap()));
    let unknown = Err("WLT-0004".to_owned());
    assert_eq!(open(&world, &json!("guess")).await, unknown);
    // Sent again: the old link ends.
    let second = send(&world, 3, &invoice).await.unwrap();
    assert_eq!(open(&world, &token).await, unknown);
    let token = second["linkToken"].clone();
    assert!(open(&world, &token).await.is_ok());
    let cancel = json!({ "invoiceId": invoice });
    world.does("CancelInvoice", 4, cancel).await.unwrap();
    let cancelled = open(&world, &token).await.unwrap();
    assert_eq!(
        cancelled["invoice"]["state"],
        "BUSINESS_INVOICE_STATE_CANCELLED"
    );
    world.seed("UPDATE business.invoice SET closed_at = now() - interval '91 days';");
    assert_eq!(open(&world, &token).await, unknown);
}

// Verifies: BUS-086.
#[tokio::test(flavor = "multi_thread")]
async fn a_document_that_must_be_registered_is_not_handed_out_before() {
    let world = shop().await;
    world.billing.heard().rule = Some(business::TaxRule::Before);
    world.billing.heard().no_documents = true;
    let invoice = create(&world, 1, 1000).await;
    assert_eq!(send(&world, 2, &invoice).await, Err("WLT-0010".to_owned()));
    let link = world.one("SELECT encode(link_hash, 'hex') FROM business.invoice");
    assert_eq!(link.len(), 64);
    assert_eq!(
        world.one("SELECT registration FROM business.invoice"),
        "waiting"
    );
    assert_eq!(world.billing.heard().handed_out, 0);
    world.billing.heard().no_documents = false;
    let sent = send(&world, 2, &invoice).await.unwrap();
    assert_eq!(sent["invoice"]["number"], 1);
    assert_eq!(world.billing.heard().registered, vec![invoice.clone()]);
    let handed = world.billing.heard().last_document.clone();
    assert!(handed.contains(r#""signature":"sig""#), "{handed}");
    assert_eq!(
        world.one("SELECT registration FROM business.invoice"),
        "done"
    );
    // Where the pack allows it later, the worker registers once.
    world.billing.heard().rule = Some(business::TaxRule::Later);
    let later = create(&world, 3, 1000).await;
    send(&world, 4, &later).await.unwrap();
    let mut context = world.context();
    assert_eq!(world.module.register_due(&mut context).await.unwrap(), 1);
    assert_eq!(world.module.register_due(&mut context).await.unwrap(), 0);
    // Without an answer on the rule nothing is numbered.
    world.billing.heard().down = true;
    let third = id("inv", "h");
    assert_eq!(send(&world, 5, &third).await, Err("WLT-0010".to_owned()));
}

/// Every operation on invoices, with a request on the invoice of the first account.
fn all_of_invoices() -> Vec<(&'static str, Value)> {
    let invoice = id("inv", "a");
    vec![
        ("CreateInvoice", draft(10)),
        (
            "ChangeInvoice",
            json!({ "invoiceId": invoice, "lines": draft(10)["lines"] }),
        ),
        ("SendInvoice", json!({ "invoiceId": invoice })),
        ("CancelInvoice", json!({ "invoiceId": invoice })),
        (
            "CreateCreditNote",
            json!({ "invoiceId": invoice, "amount": money(10) }),
        ),
        (
            "MatchPayment",
            json!({ "invoiceId": invoice, "movementId": id("mov", "a") }),
        ),
        ("ListInvoices", json!({})),
        ("GetInvoice", json!({ "invoiceId": invoice })),
        ("ListUnmatched", json!({})),
    ]
}

// Verifies: BUS-002, BUS-019.
#[tokio::test(flavor = "multi_thread")]
async fn invoices_keep_to_the_right_the_accounts_and_the_ceiling() {
    let world = shop().await;
    world.seed(&invoice("a", 1, "draft", 5000));
    let rights = |json: &str| {
        world.seed(&format!(
            "UPDATE business.member SET rights = '{json}', administer = false;"
        ));
    };
    rights("[]");
    for (key, (name, request)) in (1..).zip(all_of_invoices()) {
        let got = world.does(name, key, request).await;
        assert_eq!(got, Err("WLT-2150".to_owned()), "{name}");
    }
    // Only the second account: the invoice of the first does not exist for this person.
    let second = INVOICE_RIGHTS.replace(
        r#""allAccounts":true"#,
        &format!(r#""walletScope":["{}"]"#, id("wal", "b")),
    );
    rights(&second);
    for (key, (name, request)) in (20..).zip(all_of_invoices()) {
        let got = world.does(name, key, request).await;
        match name {
            "CreateInvoice" => assert!(got.is_ok(), "{name}: {got:?}"),
            "ListUnmatched" => {
                assert!(got.unwrap().get("payments").is_none_or(|p| p == &json!([])));
            }
            "ListInvoices" => {
                let shown = got.unwrap()["invoices"].to_string();
                assert!(!shown.contains(&id("inv", "a")));
            }
            _ => assert_eq!(got, Err("WLT-0004".to_owned()), "{name}"),
        }
    }
    let low = INVOICE_RIGHTS.replace(
        r#""allAccounts":true"#,
        r#""allAccounts":true,"maxAmount":{"currencyCode":"XAF","minorUnits":"9"}"#,
    );
    rights(&low);
    for (key, (name, request)) in (40..).zip(all_of_invoices()) {
        let got = world.does(name, key, request).await;
        if !matches!(name, "ListInvoices" | "GetInvoice" | "ListUnmatched") {
            assert_eq!(got, Err("WLT-2150".to_owned()), "{name}");
        }
    }
    assert_eq!(world.invoice_of(&id("inv", "a")), "draft 0 0");
}

// Verifies: BUS-004.
#[tokio::test(flavor = "multi_thread")]
async fn the_invoice_of_another_company_does_not_exist() {
    let world = World::empty().await;
    let mut rows = company("a", &id("pty", "t"), "team", &[&id("pty", "w")]);
    rows.push_str(&company("k", COMPANY, "team", &[PERSON]));
    rows.push_str(&invoice("a", 1, "sent", 5000));
    world.seed(&rows);
    for (key, (name, request)) in (1..).zip(all_of_invoices()) {
        let got = world.does(name, key, request).await;
        match name {
            "CreateInvoice" => assert!(got.is_ok(), "{name}: {got:?}"),
            "ListInvoices" | "ListUnmatched" => {
                assert!(!got.unwrap().to_string().contains(&id("inv", "a")));
            }
            _ => assert_eq!(got, Err("WLT-0004".to_owned()), "{name}"),
        }
    }
    assert_eq!(world.invoice_of(&id("inv", "a")), "sent 0 0");
}
