// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Mandates that a company uploads: two persons, the yes of the payer, the end by the payer,
//! and everything that does not count as a yes.

use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use aws_lc_rs::digest::{SHA256, digest};
use business::{BusinessNameCheck, PayerSays};
use kit_contract::Caller;
use kit_contract::testing::{COMPANY, OTHER_PERSON, PERSON};
use kit_flow::Boundaries;
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::asking::refused;
use crate::crash::Dies;
use crate::debits_world::{Network, charging, checked, day, row, run};
use crate::files::base64;
use crate::files_vault::Vault;
use crate::world::{World, caller, company, id, member, of_kind};

const PDF: &[u8] = b"%PDF-1.7 signed by the payer";
const GONE: &str = "01923f8e-7c1a-7000-8000-00000000ffff";

fn hash(bytes: &[u8]) -> String {
    let hash = digest(&SHA256, bytes);
    hash.as_ref().iter().fold(String::new(), |mut all, b| {
        write!(all, "{b:02x}").unwrap();
        all
    })
}

fn paper(bytes: &[u8], media: &str) -> Value {
    json!({ "position": 0, "content": base64(bytes), "head": { "kind": "mandate",
        "mediaType": media, "sizeBytes": bytes.len().to_string(), "sha256": hash(bytes) } })
}

fn asked(world: &World, reference: &str) -> Value {
    json!({ "reference": reference, "externalRef": id("xac", "a"), "signedOn": day(world, -10),
        "largest": { "currencyCode": "XAF", "minorUnits": "300" },
        "document": paper(PDF, "application/pdf") })
}

/// A company whose payer `a` is known to the wallet as this person.
async fn mandates() -> (World, Arc<Vault>, Arc<Network>) {
    let (world, vault, network) = charging().await;
    world.knows("a", b'a', BusinessNameCheck::Match);
    let payer = PartyId::parse(PERSON).unwrap();
    network.said().payers.insert(id("xac", "a"), payer);
    network.said().says = Some(PayerSays::Yes);
    (world, vault, network)
}

impl World {
    async fn uploads(&self, key: u32, reference: &str) -> Result<Value, String> {
        let done = self.does("AddMandate", key, asked(self, reference)).await;
        done.map(|answer| answer["mandate"].clone())
    }

    async fn asks(&self) {
        let mut context = self.context();
        self.module.run_mandates(&mut context).await.unwrap();
    }

    /// How many lines of this charge rest on a mandate.
    fn covered(&self, file: &str) -> String {
        self.one(&format!(
            "SELECT count(*) FROM business.debit WHERE file_id = '{file}'"
        ))
    }

    fn uploaded(&self) -> String {
        self.one("SELECT string_agg(state, ',' ORDER BY reference) FROM business.mandate_upload")
    }
}

fn seen(mandate: &Value) -> Value {
    json!({ "mandateId": mandate["mandateId"], "documentSha256": mandate["documentSha256"] })
}

fn only(mandate: &Value) -> Value {
    json!({ "mandateId": mandate["mandateId"] })
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn a_mandate_holds_after_a_second_person_and_the_yes_of_the_payer() {
    let (world, vault, network) = mandates().await;
    let mandate = world.uploads(1, "M-1").await.unwrap();
    assert_eq!(mandate["state"], "BUSINESS_MANDATE_STATE_PROPOSED");
    assert_eq!(world.uploads(1, "M-1").await.unwrap(), mandate);
    assert_eq!(vault.said().documents.len(), 1);
    let read = world.second("GetMandate", 2, only(&mandate)).await.unwrap();
    assert_eq!(read["document"]["content"], base64(PDF));
    assert_eq!(
        read["document"]["head"],
        paper(PDF, "application/pdf")["head"]
    );
    refused(
        world.does("ConfirmMandate", 3, seen(&mandate)).await,
        "WLT-2171",
    );
    let mut other = seen(&mandate);
    other["documentSha256"] = json!("0".repeat(64));
    refused(world.second("ConfirmMandate", 4, other).await, "WLT-0006");
    world.asks().await;
    assert_eq!(world.uploaded(), "proposed", "nobody confirmed it");
    let done = world.second("ConfirmMandate", 5, seen(&mandate)).await;
    assert_eq!(
        done.unwrap()["mandate"]["state"],
        "BUSINESS_MANDATE_STATE_ASKING"
    );
    let line = row(&world, "a", 300, 1, "M-1");
    let early = checked(&world, 10, &line, 0).await.unwrap();
    assert_eq!(world.covered(&early), "0", "the payer has not answered");
    network.said().says = Some(PayerSays::Waiting);
    world.asks().await;
    assert_eq!(world.uploaded(), "asking");
    network.said().says = None;
    let mut context = world.context();
    assert!(world.module.run_mandates(&mut context).await.is_err());
    assert_eq!(world.uploaded(), "asking", "no answer is not a yes");
    network.said().says = Some(PayerSays::Yes);
    world.asks().await;
    assert_eq!(world.uploaded(), "active");
    world.asks().await;
    world.asks().await;
    assert_eq!(network.said().told.len(), 1, "the payer is told once");
    let file = checked(&world, 20, &line, 0).await.unwrap();
    assert_eq!(world.covered(&file), "1");
    let over = row(&world, "a", 301, 1, "M-1");
    let over = checked(&world, 30, &over, 0).await.unwrap();
    assert_eq!(world.covered(&over), "0", "above the largest amount");
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn the_payer_sees_the_own_mandate_and_ends_it_before_the_debit() {
    let (world, _, network) = mandates().await;
    let mandate = world.uploads(1, "M-1").await.unwrap();
    let list = of_kind("ListMandates", Caller::Customer);
    let end = of_kind("EndMandate", Caller::Customer);
    let shown = world.ask(&list, "ListMandates", 2, json!({})).await;
    assert_eq!(shown.unwrap()["mandates"], Value::Null, "only a proposal");
    let confirmed = world.second("ConfirmMandate", 3, seen(&mandate)).await;
    confirmed.unwrap();
    world.asks().await;
    let shown = world
        .ask(&list, "ListMandates", 4, json!({}))
        .await
        .unwrap();
    let own = &shown["mandates"][0];
    assert_eq!(own["companyId"], COMPANY);
    assert_eq!(own["mandateId"], mandate["mandateId"]);
    assert_eq!(own["proposedBy"], Value::Null);
    assert_eq!(own["confirmedBy"], Value::Null);
    let line = row(&world, "a", 300, 1, "M-1");
    let file = checked(&world, 10, &line, 1).await.unwrap();
    crate::debits_world::approved(&world, 20, &file).await;
    // Somebody else's and one that never was: the same answer.
    let other = end.clone().another();
    let list_other = list.clone().another();
    let none = world.ask(&list_other, "ListMandates", 5, json!({})).await;
    assert_eq!(none.unwrap()["mandates"], Value::Null);
    refused(
        world.ask(&other, "EndMandate", 6, only(&mandate)).await,
        "WLT-0004",
    );
    let unknown = json!({ "mandateId": GONE });
    refused(world.ask(&end, "EndMandate", 7, unknown).await, "WLT-0004");
    for _ in 0..2 {
        let done = world.ask(&end, "EndMandate", 8, only(&mandate)).await;
        assert_eq!(done.unwrap()["state"], "BUSINESS_MANDATE_STATE_ENDED");
    }
    crate::debits_world::arrives(&world, &file, 1);
    run(&world).await;
    assert_eq!(network.said().collected, Vec::<String>::new());
    assert_eq!(world.one("SELECT why FROM business.debit"), "mandate");
    // The reference stays that of the mandate that ended.
    refused(world.uploads(9, "M-1").await, "WLT-0006");
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_a_signed_mandate_of_a_known_account_is_not_taken() {
    let (world, vault, network) = mandates().await;
    let with = |key: &str, value: Value| {
        let mut request = asked(&world, "M-1");
        request[key] = value;
        request
    };
    let mut cut = paper(PDF, "application/pdf");
    cut["content"] = json!(base64(b"%PDF-1.7 of another"));
    let zero = json!({ "currencyCode": "XAF", "minorUnits": "0" });
    let wrong = [
        with("document", cut),
        with("document", paper(PDF, "image/png")),
        with("document", paper(PDF, "text/html")),
        with("document", paper(b"no such file", "application/pdf")),
        with("largest", zero),
        with("signedOn", json!(day(&world, 1))),
        with("signedOn", json!(day(&world, -400))),
        with("reference", json!("two words")),
    ];
    for (key, request) in (1..).zip(wrong) {
        refused(world.does("AddMandate", key, request).await, "WLT-0002");
    }
    let foreign = with("externalRef", json!(id("xac", "z")));
    refused(world.does("AddMandate", 20, foreign).await, "WLT-0004");
    vault.said().infected = true;
    refused(world.uploads(21, "M-1").await, "WLT-2161");
    vault.said().infected = false;
    network.said().off = true;
    refused(world.uploads(22, "M-1").await, "WLT-0013");
    network.said().off = false;
    network.said().down = true;
    assert!(world.uploads(23, "M-1").await.is_err());
    network.said().down = false;
    world.seed(
        "UPDATE business.member SET rights = jsonb_set(rights::jsonb, '{0,maxAmount}',
        '{\"currencyCode\":\"XAF\",\"minorUnits\":\"299\"}');",
    );
    refused(world.uploads(24, "M-1").await, "WLT-2150");
    world.seed("UPDATE business.member SET rights = '[]';");
    refused(world.uploads(25, "M-1").await, "WLT-2150");
    for name in ["ConfirmMandate", "EndMandate", "GetMandate", "ListMandates"] {
        let request = match name {
            "ListMandates" => json!({}),
            "ConfirmMandate" => json!({ "mandateId": GONE, "documentSha256": hash(PDF) }),
            _ => json!({ "mandateId": GONE }),
        };
        refused(
            world.ask(&caller(name), name, 26, request).await,
            "WLT-2150",
        );
    }
    let count = world.one("SELECT count(*) FROM business.mandate_upload");
    assert_eq!(count, "0");
    assert_eq!(vault.said().documents.len(), 0);
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn a_payer_who_says_no_ends_it_and_the_document_stands_in_no_table() {
    let (world, _, network) = mandates().await;
    let mandate = world.uploads(1, "M-1").await.unwrap();
    refused(world.uploads(2, "M-1").await, "WLT-0006");
    world
        .second("ConfirmMandate", 3, seen(&mandate))
        .await
        .unwrap();
    network.said().says = Some(PayerSays::No);
    world.asks().await;
    assert_eq!(world.uploaded(), "refused");
    assert_eq!(world.one("SELECT count(*) FROM business.mandate"), "0");
    refused(
        world.does("EndMandate", 4, only(&mandate)).await,
        "WLT-0006",
    );
    // A new paper with the same reference begins again.
    let again = world.uploads(5, "M-1").await.unwrap();
    assert_ne!(again["mandateId"], mandate["mandateId"]);
    let ended = world.does("EndMandate", 6, only(&again)).await.unwrap();
    assert_eq!(ended["state"], "BUSINESS_MANDATE_STATE_ENDED");
    refused(
        world.second("ConfirmMandate", 7, seen(&again)).await,
        "WLT-0006",
    );
    let content = base64(PDF);
    let kept = format!(
        "SELECT count(*) FROM (SELECT content AS t FROM business.request
         UNION ALL SELECT answer FROM business.request
         UNION ALL SELECT to_jsonb(a)::text FROM business.audit a
         UNION ALL SELECT to_jsonb(u)::text FROM business.mandate_upload u) AS x
         WHERE strpos(x.t, '{content}') > 0"
    );
    assert_eq!(world.one(&kept), "0");
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn a_sole_owner_confirms_alone_and_waits() {
    let (world, _, _) = mandates().await;
    world.seed(&format!(
        "DELETE FROM business.member WHERE party_id <> '{PERSON}';
         UPDATE business.account SET mode = 'single_owner';"
    ));
    let mandate = world.uploads(1, "M-1").await.unwrap();
    let done = world.does("ConfirmMandate", 2, seen(&mandate)).await;
    assert_eq!(
        done.unwrap()["mandate"]["state"],
        "BUSINESS_MANDATE_STATE_WAITING_PERIOD"
    );
    world.asks().await;
    assert_eq!(world.uploaded(), "waiting_period");
    assert_eq!(
        world.one(
            "SELECT holds_from - transaction_timestamp() > interval '23 hours 50 minutes'
             FROM business.mandate_upload"
        ),
        "t"
    );
    world.seed("UPDATE business.mandate_upload SET holds_from = transaction_timestamp();");
    world.asks().await;
    assert_eq!(world.uploaded(), "active");
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_lets_nobody_make_a_mandate_by_hand() {
    let (world, _, _) = mandates().await;
    world.seed(
        &(company("b", &id("pty", "b"), "team", &[OTHER_PERSON])
            + &member("b", PERSON, "active", true)),
    );
    let mandate = world.uploads(1, "M-1").await.unwrap();
    let which = mandate["mandateId"].as_str().unwrap();
    for change in ["state = 'active'", "max_minor = 9"] {
        let forced = world.as_module(&format!("UPDATE business.mandate_upload SET {change}"));
        assert!(forced.unwrap_err().contains("permission denied"));
    }
    let own = "UPDATE business.mandate_upload SET state = 'asking', confirmed_by =
        proposed_by, holds_from = transaction_timestamp()";
    for change in [
        own,
        "UPDATE business.mandate_upload SET state = 'active'",
        "UPDATE business.mandate_upload SET max_minor = 9",
        "UPDATE business.mandate_upload SET document_hash = repeat('0', 64)",
    ] {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'business.AddUser', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let done = world
            .db
            .psql("postgres", &["BEGIN", cause, change, "COMMIT"]);
        let why = done.unwrap_err();
        assert!(
            why.contains("fixed") || why.contains("second person"),
            "{change}: {why}"
        );
    }
    // Another company does not reach it, and an unasked settlement does nothing.
    let hash = mandate["documentSha256"].as_str().unwrap();
    let other = id("biz", "b");
    let confirm = format!(
        "SELECT business.confirm_mandate('{other}', '{which}', '{PERSON}', '{hash}', 86400)"
    );
    assert!(world.as_module(&confirm).unwrap().contains("NOT_FOUND"));
    let end = format!("SELECT business.end_upload('{other}', '{which}', '{PERSON}')");
    assert!(world.as_module(&end).unwrap().contains("NOT_FOUND"));
    let settle = format!("SELECT business.settle_mandate('{which}', true, 365)");
    assert!(world.as_module(&settle).unwrap().contains("LATER"));
    assert_eq!(world.uploaded(), "proposed");
}

// Verifies: BUS-084.
#[tokio::test(flavor = "multi_thread")]
async fn a_crash_at_any_step_leaves_one_mandate_and_one_document() {
    let (world, vault, network) = mandates().await;
    let mut died = 0;
    let mandate = loop {
        let mut dying = world.clone();
        let left = AtomicU32::new(died);
        dying.module = world
            .module
            .clone()
            .watched_by(Boundaries::watched(Arc::new(Dies { left })));
        #[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
        let task = tokio::spawn(async move { dying.uploads(1, "M-1").await });
        if let Ok(done) = task.await {
            break done.unwrap();
        }
        died += 1;
        assert!(died < 20, "a step stops for ever");
    };
    assert!(died >= 4, "{died}");
    assert_eq!(vault.said().documents.len(), 1);
    world
        .second("ConfirmMandate", 2, seen(&mandate))
        .await
        .unwrap();
    for left in 0..6 {
        let mut dying = world.clone();
        let left = AtomicU32::new(left);
        dying.module = world
            .module
            .clone()
            .watched_by(Boundaries::watched(Arc::new(Dies { left })));
        #[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
        let task = tokio::spawn(async move { dying.asks().await });
        drop(task.await);
    }
    world.asks().await;
    assert_eq!(world.uploaded(), "active");
    assert_eq!(world.one("SELECT count(*) FROM business.mandate"), "1");
    // Told again under the same ID, which the receiver counts once.
    let told = network.said().told.clone();
    assert!(told.iter().all(|one| *one == told[0]));
    assert_eq!(world.one("SELECT told FROM business.mandate_upload"), "t");
}
