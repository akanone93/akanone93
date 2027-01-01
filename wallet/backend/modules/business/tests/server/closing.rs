// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Announcements, the yearly review, the record, closing and change of owner, and the map of
//! rights.

use std::collections::{BTreeMap, BTreeSet};

use business::Application;
use kit_contract::shared::closure::{
    CloseRequest, ClosureParticipant, ListObligationsRequest, OPERATIONS as CLOSURE, op,
};
use kit_contract::testing::{Ask, COMPANY, OTHER_PERSON, PERSON};
use kit_contract::{Body, EntityRef, Wire, enter, leave};
use serde_json::{Value, json};

use crate::asking::{party, refused};
use crate::world::{TWO, World, company, id, member, order, uuid, waiting};

fn count(world: &World, kind: &str) -> String {
    world.one(&format!(
        "SELECT count(*) FROM business.kit_outbox WHERE kind = 'business.{kind}.v1'"
    ))
}

async fn work(world: &World) {
    let mut context = world.context();
    world.module.run_due(&mut context).await.unwrap();
}

/// A call of the shared interface of closing, as the system makes it.
pub(crate) async fn closure(world: &World, name: &str, request: Value) -> Result<Value, String> {
    let operation = CLOSURE.iter().find(|o| o.name == name).unwrap();
    let ask = Ask::by(operation, operation.access.first().unwrap());
    let call = ask.call().unwrap();
    let mut context = world.context();
    let body = Body::new(request);
    let refusal = |failed: String| failed;
    if name == "Close" {
        let (admitted, request) =
            enter::<op::Close>(&call, body).map_err(|e| refusal(format!("{e:?}")))?;
        let request: CloseRequest = request;
        let done = world.module.close(&mut context, &admitted, request).await;
        done.map(|a| a.write()).map_err(|e| format!("{e:?}"))
    } else {
        let (admitted, request) =
            enter::<op::ListObligations>(&call, body).map_err(|e| refusal(format!("{e:?}")))?;
        let request: ListObligationsRequest = request;
        let done = world
            .module
            .list_obligations(&mut context, &admitted, request)
            .await;
        done.map(|a| leave(&a).into_value())
            .map_err(|e| format!("{e:?}"))
    }
}

// Verifies: BUS-015, BUS-018.
#[tokio::test(flavor = "multi_thread")]
async fn administrators_hear_what_was_withdrawn_and_what_the_guard_did_not_take() {
    let world = World::pair().await;
    world.seed(&waiting(1, PERSON, &id("pty", "m")));
    let change = json!({ "changeId": uuid(1), "contentHash": "ab".repeat(32) });
    world.others.said().engine.refuses = true;
    assert!(world.second_approves(1, &change).await.is_err());
    assert!(world.second_approves(3, &change).await.is_err());
    assert_eq!(count(&world, "changeNotApplied"), "1");
    let second = World::pair().await;
    second.seed(&waiting(2, PERSON, &id("pty", "n")));
    let request = json!({ "changeId": uuid(2) });
    second
        .does("WithdrawChange", 2, request.clone())
        .await
        .unwrap();
    second.does("WithdrawChange", 2, request).await.unwrap();
    work(&second).await;
    assert_eq!(count(&second, "changeNotApplied"), "1");
}

// Verifies: BUS-113, BUS-115.
#[tokio::test(flavor = "multi_thread")]
async fn a_review_asks_and_a_missed_one_leaves_an_administrator() {
    let world = World::pair().await;
    let k = id("pty", "k");
    world.seed(&member("a", &k, "active", false));
    world.seed("UPDATE business.member SET reviewed_at = now() - interval '366 days';");
    work(&world).await;
    assert_eq!(count(&world, "reviewDue"), "1");
    let account = world.does("GetAccount", 1, json!({})).await.unwrap();
    let named: Vec<&str> = account["attention"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|one| one["code"].as_str())
        .collect();
    assert_eq!(
        named,
        ["supplier.paid_alone", "signin.unused", "review.due"]
    );
    let of = |ids: &[&str]| json!({ "partyIds": ids });
    refused(
        world.does("ConfirmUsers", 2, of(&[PERSON])).await,
        "WLT-2157",
    );
    let stranger = id("pty", "z");
    refused(
        world.does("ConfirmUsers", 3, of(&[&stranger])).await,
        "WLT-0004",
    );
    let done = world.does("ConfirmUsers", 4, of(&[&k])).await.unwrap();
    assert_eq!(done["confirmed"], 1);
    // Both administrators miss it: one of them stays, the confirmed user too.
    world.seed(
        "UPDATE business.member SET review_asked_at = now() - interval '31 days'
        WHERE review_asked_at IS NOT NULL;",
    );
    work(&world).await;
    let active = "SELECT count(*) FROM business.member WHERE state = 'active' AND administer";
    assert_eq!(world.one(active), "1");
    assert_eq!(world.state_of("a", &k), "active");
    assert_eq!(count(&world, "userRemoved"), "1");
    world.seed("UPDATE business.member SET administer = false;");
    refused(world.does("ConfirmUsers", 5, of(&[&k])).await, "WLT-2150");
}

// Verifies: BUS-114.
#[tokio::test(flavor = "multi_thread")]
async fn the_record_shows_each_action_and_nobody_writes_it() {
    let world = World::pair().await;
    let request = json!({ "partyIds": [OTHER_PERSON] });
    world.does("ConfirmUsers", 1, request).await.unwrap();
    let audit = world.does("GetAudit", 2, json!({})).await.unwrap();
    let actions: BTreeSet<&str> = audit["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert!(actions.contains("op.confirm_users"), "{actions:?}");
    assert!(actions.contains("user.confirmed"), "{actions:?}");
    for statement in [
        "UPDATE business.audit SET action = 'x'",
        "DELETE FROM business.audit",
        "INSERT INTO business.audit (account_id, actor, action, subject, cause_id)
         SELECT id, 'system', 'x', id, gen_random_uuid() FROM business.account",
    ] {
        let answer = world.as_module(statement).unwrap_err();
        assert!(answer.contains("42501"), "{statement}: {answer}");
    }
}

// Verifies: BUS-114.
#[tokio::test(flavor = "multi_thread")]
async fn sign_ins_are_those_of_an_own_user() {
    let world = World::pair().await;
    let seen = json!({ "at": "2026-12-01T09:15:04.120Z", "deviceKind": "phone" });
    let seen = business::BusinessSignIn::accept(seen).unwrap();
    world.others.said().engine.sign_ins = vec![seen];
    let of = |party: &str| json!({ "partyId": party });
    let done = world
        .does("ListSignIns", 1, of(OTHER_PERSON))
        .await
        .unwrap();
    assert_eq!(done["signIns"][0]["deviceKind"], "phone");
    let stranger = id("pty", "z");
    refused(
        world.does("ListSignIns", 2, of(&stranger)).await,
        "WLT-0004",
    );
    world.others.said().engine.silent = true;
    assert!(
        world
            .does("ListSignIns", 3, of(OTHER_PERSON))
            .await
            .is_err()
    );
    world.seed("UPDATE business.member SET administer = false;");
    refused(
        world.does("ListSignIns", 4, of(OTHER_PERSON)).await,
        "WLT-2150",
    );
}

// Verifies: BUS-120.
#[tokio::test(flavor = "multi_thread")]
async fn a_company_closes_only_when_nothing_is_open() {
    let world = World::pair().await;
    world.seed(&order(1, OTHER_PERSON, "executing", TWO));
    refused(world.does("RequestClosure", 1, json!({})).await, "WLT-2185");
    let asked = json!({ "partyId": COMPANY });
    let open = closure(&world, "ListObligations", asked.clone())
        .await
        .unwrap();
    assert_eq!(open["obligations"][0]["action"], "business.WithdrawOrder");
    world.seed("UPDATE business.orders SET state = 'done';");
    // Money in a wallet, or a part that does not answer, keeps it open.
    let wallet = EntityRef::parse(&id("wal", "a")).unwrap();
    world.others.said().engine.obligations = vec![wallet];
    let kept = world.does("RequestClosure", 2, json!({})).await.unwrap();
    assert_eq!(kept["state"], "BUSINESS_ACCOUNT_STATE_ACTIVE");
    world.others.said().engine.obligations.clear();
    world.others.said().engine.silent = true;
    assert!(world.does("RequestClosure", 3, json!({})).await.is_err());
    world.others.said().engine.silent = false;
    let close = json!({ "partyId": COMPANY, "closureId": id("cas", "a") });
    assert!(closure(&world, "Close", close.clone()).await.is_err());
    let done = world.does("RequestClosure", 4, json!({})).await.unwrap();
    assert_eq!(done["state"], "BUSINESS_ACCOUNT_STATE_CLOSING");
    // Nothing new begins, whoever writes.
    let insert = format!(
        "INSERT INTO business.collection (account_id) VALUES ('{}')",
        id("biz", "a")
    );
    let refusal = world.db.psql("postgres", &[&insert]).unwrap_err();
    assert!(
        refusal.contains("WC003") && refusal.contains("closing"),
        "{refusal}"
    );
    world.seed(&format!(
        "INSERT INTO business.technical_user (id, account_id, party_id, key_fingerprint, rights,
             allowed_addresses, state, cause_id)
         VALUES ('{}', '{}', '{}', '{}', '[]', '{{192.0.2.1}}', 'active', gen_random_uuid());",
        uuid(9),
        id("biz", "a"),
        id("pty", "s"),
        "cd".repeat(32)
    ));
    closure(&world, "Close", close.clone()).await.unwrap();
    closure(&world, "Close", close).await.unwrap();
    let software = "SELECT state FROM business.technical_user";
    assert_eq!(world.one(software), "revoked");
    assert_eq!(world.one("SELECT state FROM business.account"), "closed");
    assert_eq!(world.state_of("a", OTHER_PERSON), "removed");
    assert_eq!(count(&world, "accountClosed"), "1");
}

// Verifies: BUS-120.
#[tokio::test(flavor = "multi_thread")]
async fn only_an_owner_asks_and_a_suspended_company_releases_nothing() {
    let world = World::empty().await;
    let owner = id("pty", "w");
    world.seed(
        &(company("a", COMPANY, "team", &[&owner])
            + &member("a", PERSON, "active", true)
            + &order(1, PERSON, "approved", TWO)),
    );
    refused(world.does("RequestClosure", 1, json!({})).await, "WLT-2150");
    world.seed("UPDATE business.account SET state = 'suspended', suspended_by = 'staff';");
    let release = format!("SELECT business.start_release('{}', current_date)", uuid(1));
    world.as_module(&release).unwrap();
    assert_eq!(
        world.one("SELECT release_started FROM business.orders"),
        "f"
    );
}

// Verifies: BUS-121.
#[tokio::test(flavor = "multi_thread")]
async fn a_former_owner_loses_every_right_and_the_orders_return() {
    let world = World::empty().await;
    let new = id("pty", "w");
    world.seed(
        &(company("a", COMPANY, "team", &[PERSON])
            + &member("a", OTHER_PERSON, "active", true)
            + &order(1, PERSON, "waiting", TWO)),
    );
    let found = Application {
        organisation: party(COMPANY),
        owners: vec![party(&new)],
        region: None,
    };
    let application = id("app", "k");
    let mut context = world.context();
    let changed = world
        .module
        .company_owners_changed(&mut context, &application, party(COMPANY));
    assert!(changed.await.is_err());
    world
        .others
        .said()
        .applications
        .insert(application.clone(), found);
    let changed = world
        .module
        .company_owners_changed(&mut context, &application, party(COMPANY));
    changed.await.unwrap();
    assert_eq!(world.state_of("a", PERSON), "removed");
    assert_eq!(world.state_of("a", &new), "active");
    assert_eq!(world.order_state(&uuid(1)), "draft");
    refused(world.does("GetAccount", 1, json!({})).await, "WLT-2150");
}

/// Who is told of an order, as the query of the module finds it.
fn told(world: &World, order: Option<&str>) -> String {
    let order = order.map_or("NULL".to_owned(), |id| format!("'{id}'"));
    let query = include_str!("../../queries/told.sql")
        .replace("$1", &format!("'{}'", id("biz", "a")))
        .replace("$2", &order)
        .replace("$3", "NULL::text");
    let lines = query.lines().filter(|line| !line.starts_with("--"));
    let query: Vec<&str> = lines.collect();
    world.one(&format!(
        "SELECT coalesce(string_agg(party_id, ' ' ORDER BY party_id), '') FROM ({}) AS q",
        query.join("\n")
    ))
}

// Verifies: BUS-006, MSG-001.
#[tokio::test(flavor = "multi_thread")]
async fn who_made_an_order_is_told_and_a_removed_user_never() {
    let world = World::empty().await;
    world.seed(
        &(company("a", COMPANY, "team", &[PERSON])
            + &member("a", OTHER_PERSON, "active", false)
            + &order(1, OTHER_PERSON, "waiting", TWO)),
    );
    assert_eq!(told(&world, Some(&uuid(1))), OTHER_PERSON);
    assert_eq!(told(&world, None), PERSON, "a change is for administrators");
    assert_eq!(told(&world, Some(&uuid(7))), PERSON, "an unknown order");
    for state in ["suspended", "removed"] {
        world.seed(&format!(
            "UPDATE business.member SET state = '{state}' WHERE party_id = '{OTHER_PERSON}';"
        ));
        assert_eq!(told(&world, Some(&uuid(1))), PERSON, "{state}");
    }
}

/// The rows of §10.2: for each operation the rights of persons of a company that open it.
fn table() -> BTreeMap<String, BTreeSet<String>> {
    let document = include_str!("../../../../../docs/modules/business.md");
    let part = document.split("### 10.2").nth(1).unwrap();
    let part = part.split("\n## ").next().unwrap();
    let mut found = BTreeMap::<String, BTreeSet<String>>::new();
    for line in part.lines().filter(|l| l.starts_with("| `company.")) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let right = cells[1].trim_matches('`');
        let mut module = "";
        for name in cells[3].split('`').skip(1).step_by(2) {
            let (of, operation) = name.split_once('.').unwrap_or((module, name));
            module = of;
            let full = format!("{of}.{operation}");
            found.entry(full).or_default().insert(right.to_owned());
        }
    }
    found
}

fn declared(folder: &std::path::Path, found: &mut BTreeMap<String, BTreeSet<String>>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            declared(&path, found);
        } else if path.ends_with("interface/operations.rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            for block in text.split("full_name: \"").skip(1) {
                let name = block.split('"').next().unwrap();
                let rights = block.split("permissions: &[").nth(1).unwrap();
                let rights = rights.split(']').next().unwrap();
                let own = rights.split('"').skip(1).step_by(2);
                let own = own.filter(|r| r.starts_with("company."));
                found.insert(name.to_owned(), own.map(str::to_owned).collect());
            }
        }
    }
}

// Verifies: BUS-019.
#[test]
fn the_map_of_every_module_is_that_of_the_table() {
    let mut programs = BTreeMap::new();
    let modules = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    declared(modules, &mut programs);
    let table = table();
    assert!(programs.len() > 200 && table.len() > 100);
    let none = BTreeSet::new();
    let wrong: Vec<_> = programs
        .iter()
        // Another module carries the rights of its own document: never more than the table.
        .filter(|(name, rights)| {
            let named = table.get(*name).unwrap_or(&none);
            !rights.is_subset(named) || (name.starts_with("business.") && named != *rights)
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// Verifies: BUS-111, BUS-120.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_serves_once_and_a_running_file_keeps_the_company_open() {
    let world = World::pair().await;
    world.seed(&order(1, OTHER_PERSON, "waiting", TWO));
    let vote = |party: &str, approval: &str| {
        format!(
            "INSERT INTO business.vote (order_id, content_version, party_id, seat, decision,
             approval_id, content_hash, cause_id) VALUES ('{}', 1, '{party}', '{party}',
             'approved', {approval}, '{}', gen_random_uuid())",
            uuid(1),
            "ab".repeat(32)
        )
    };
    let used = format!("'{}'", id("apr", "a"));
    let off = "ALTER TABLE business.vote DISABLE TRIGGER USER";
    let without = world.db.psql("postgres", &[off, &vote(PERSON, "NULL")]);
    assert!(without.unwrap_err().contains("23514"));
    let first = vote(PERSON, &used);
    world.db.psql("postgres", &[off, &first]).unwrap();
    let again = world
        .db
        .psql("postgres", &[off, &vote(OTHER_PERSON, &used)]);
    assert!(again.unwrap_err().contains("23505"));
    let file = format!(
        "UPDATE business.orders SET state = 'done';
         ALTER TABLE business.file DISABLE TRIGGER USER;
         INSERT INTO business.file (id, account_id, creator_id, kind, format, state,
             source_wallet, file_hash, cause_id)
         VALUES ('{}', '{}', '{PERSON}', 'suppliers', 'template_csv', 'executing', '{}',
             '{}', gen_random_uuid());",
        id("blk", "a"),
        id("biz", "a"),
        id("wal", "a"),
        "ab".repeat(32)
    );
    world.seed(&file);
    refused(world.does("RequestClosure", 1, json!({})).await, "WLT-2185");
    // A file that waits for cover, and a stopped one whose last line has no end yet.
    world.seed("UPDATE business.file SET state = 'scheduled';");
    refused(world.does("RequestClosure", 2, json!({})).await, "WLT-2185");
    world.seed(&format!(
        "UPDATE business.file SET state = 'stopped';
         INSERT INTO business.file_line (file_id, row_no, target_id, target_hash, amount_minor,
             verdict, state, cause_id)
         VALUES ('{}', 2, '{}', '{}', 5, 'good', 'pending', gen_random_uuid());",
        id("blk", "a"),
        id("xac", "a"),
        "ab".repeat(32)
    ));
    refused(world.does("RequestClosure", 3, json!({})).await, "WLT-2185");
    assert_eq!(world.one("SELECT state FROM business.account"), "active");
}
