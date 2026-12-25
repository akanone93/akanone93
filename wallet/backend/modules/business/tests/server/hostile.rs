// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The functions of the module called as its role with hostile values: what the database can
//! decide, it decides.

use std::fmt::Write as _;

use kit_contract::testing::{COMPANY, OTHER_PERSON, PERSON};

use crate::world::{TWO, World, company, id, member, order, supplier, uuid, waiting};

/// Refused by the database, with this text of code `WC003`.
fn refused(done: Result<String, String>, text: &str) {
    let error = done.unwrap_err();
    assert!(error.contains("WC003") && error.contains(text), "{error}");
}

fn answered(done: Result<String, String>, word: &str) {
    let answer = done.unwrap();
    assert!(answer.contains(word), "{answer}");
}

/// Company `a` of two administrators and company `b` of another organisation.
async fn two_companies() -> World {
    let world = World::pair().await;
    let owner = id("pty", "z");
    world.seed(&company("b", &id("pty", "y"), "team", &[&owner]));
    world
}

// Verifies: BUS-003, BUS-015.
#[tokio::test(flavor = "multi_thread")]
async fn no_answer_is_neither_a_yes_nor_a_no() {
    let world = World::pair().await;
    let account = id("biz", "a");
    world.seed(&waiting(1, PERSON, &id("pty", "m")));
    let hash = "ab".repeat(32);
    let decide = format!(
        "SELECT business.decide_change('{account}', '{}', '{OTHER_PERSON}', NULL, '{hash}')",
        uuid(1)
    );
    refused(world.as_module(&decide), "a decision");
    assert_eq!(world.one("SELECT state FROM business.change"), "waiting");
    let vote = format!(
        "SELECT business.cast_vote('{account}', '{}', '{OTHER_PERSON}', NULL, 1, '{hash}',
         NULL, NULL, current_date)",
        uuid(2)
    );
    refused(world.as_module(&vote), "a decision");
    refused(
        world.as_module(&format!("SELECT business.released('{}', NULL)", uuid(2))),
        "an answer",
    );
    refused(
        world.as_module(&format!(
            "SELECT business.set_status('{account}', NULL, 'stf_1', 'stf_2')"
        )),
        "two persons of the staff",
    );
}

// Verifies: BUS-007.
#[tokio::test(flavor = "multi_thread")]
async fn the_staff_restores_by_two_and_gives_no_right() {
    let world = World::pair().await;
    let account = id("biz", "a");
    let staff = id("stf", "a");
    refused(
        world.as_module(&format!(
            "SELECT business.set_status('{account}', false, '{PERSON}', '{staff}')"
        )),
        "two persons of the staff",
    );
    let second = id("stf", "b");
    refused(
        world.as_module(&format!(
            "SELECT business.reset_administrator('{account}', '{}', '{staff}', '{second}',
             false, '[{{\"service\":\"BUSINESS_RIGHT_SERVICE_PAYMENTS\"}}]', 604800)",
            id("pty", "m")
        )),
        "the staff gives no right",
    );
}

// Verifies: BUS-007.
#[tokio::test(flavor = "multi_thread")]
async fn a_restriction_of_the_party_outlives_another_suspension() {
    let world = World::pair().await;
    let account = id("biz", "a");
    let (one, two) = (id("stf", "a"), id("stf", "b"));
    let state = "SELECT state || ' ' || coalesce(suspended_by, '-') FROM business.account";
    let status = |suspend: bool| {
        format!("SELECT business.set_status('{account}', {suspend}, '{one}', '{two}')")
    };
    world.as_module(&status(true)).unwrap();
    world
        .as_module(&format!("SELECT business.party_changed('{COMPANY}', true)"))
        .unwrap();
    answered(world.as_module(&status(false)), "suspended");
    assert_eq!(world.one(state), "suspended party");
    // What is not known restricts.
    world
        .as_module(&format!("SELECT business.party_changed('{COMPANY}', NULL)"))
        .unwrap();
    assert_eq!(world.one(state), "suspended party");
    world
        .as_module(&format!(
            "SELECT business.party_changed('{COMPANY}', false)"
        ))
        .unwrap();
    assert_eq!(world.one(state), "active -");
}

// Verifies: BUS-073, BUS-090.
#[tokio::test(flavor = "multi_thread")]
async fn a_wallet_of_another_company_is_never_taken() {
    let world = two_companies().await;
    let (mine, other) = (id("biz", "a"), id("wal", "b"));
    let text = "wallet of another company";
    world.seed(&format!(
        "UPDATE business.account SET wallet_ids = '{{}}' WHERE id = '{mine}';"
    ));
    refused(
        world.as_module(&format!("SELECT business.add_wallet('{mine}', '{other}')")),
        text,
    );
    refused(
        world.as_module(&format!(
            "SELECT business.create_invoice('{}', '{mine}', '{other}', '{{}}', '{PERSON}')",
            id("inv", "a")
        )),
        text,
    );
    refused(
        world.as_module(&format!(
            "SELECT business.create_collection('{}', '{mine}', '{other}', '{{}}', '{PERSON}')",
            uuid(1)
        )),
        text,
    );
    refused(
        world.as_module(&format!(
            "SELECT business.ask_export('{}', '{mine}', '{other}', '2026-01-01',
             '2026-01-02', 'csv', '{PERSON}')",
            uuid(2)
        )),
        text,
    );
}

// Verifies: BUS-012, BUS-063.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_who_is_no_user_neither_proposes_confirms_nor_comments() {
    let world = World::pair().await;
    let (account, nobody) = (id("biz", "a"), id("pty", "n"));
    world.seed(&(supplier(1, "a", PERSON, "proposed") + &order(2, PERSON, "waiting", TWO)));
    answered(
        world.as_module(&format!(
            "SELECT business.confirm_supplier('{account}', '{}', '{nobody}', NULL, 0)",
            uuid(1)
        )),
        "FORBIDDEN",
    );
    answered(
        world.as_module(&format!(
            "SELECT business.put_supplier(true, '{}', '{account}', '{nobody}', '{}', '*1',
             '{}', 'match')",
            uuid(3),
            id("xac", "c"),
            "c".repeat(64)
        )),
        "FORBIDDEN",
    );
    let comment = world.as_module(&format!(
        "SELECT 'said:' || coalesce(business.add_comment('{account}', '{}', '{nobody}',
         '{}', false)::text, 'none')",
        uuid(2),
        id("nte", "a")
    ));
    answered(comment, "said:none");
}

// Verifies: BUS-007, BUS-113.
#[tokio::test(flavor = "multi_thread")]
async fn zero_waits_as_long_as_the_shortest_setting() {
    let world = World::empty().await;
    let account = id("biz", "a");
    world.seed(
        &(company("a", COMPANY, "single_owner", &[PERSON])
            + &member("a", OTHER_PERSON, "active", true)),
    );
    let asked = format!(
        "SELECT business.propose('{}', '{account}', 'user_add', '{}',
         '{{\"rights\":[],\"administer\":false,\"external\":false,\"invite_seconds\":60}}',
         '{PERSON}', 0)",
        uuid(1),
        id("pty", "m")
    );
    answered(world.as_module(&asked), "OK");
    assert_eq!(
        world.one(
            "SELECT effective_at > transaction_timestamp() + interval '23 hours'
             FROM business.change"
        ),
        "t"
    );
    world.as_module("SELECT business.review_run(0, 0)").unwrap();
    assert_eq!(
        world.one("SELECT count(*) FROM business.member WHERE state = 'active'"),
        "2"
    );
}

// Verifies: BUS-017, BUS-120.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_new_begins_while_suspended_or_closing() {
    let world = World::pair().await;
    world.seed(&format!(
        "{} UPDATE business.account SET state = 'suspended', suspended_by = 'staff';",
        order(1, PERSON, "draft", TWO)
    ));
    answered(
        world.as_module(&format!("SELECT business.send_order('{}')", uuid(1))),
        "FORBIDDEN",
    );
    let (invoice, account, wallet) = (id("inv", "a"), id("biz", "a"), id("wal", "a"));
    world.seed(&format!(
        "UPDATE business.account SET state = 'closing', suspended_by = NULL;
         INSERT INTO business.invoice (id, account_id, wallet_id, series, customer_ref,
            lines, currency, net, tax, gross, due_date, state, created_by, cause_id)
         VALUES ('{invoice}', '{account}', '{wallet}', 'A', '{}', '[{{}}]', 'XAF', 10, 0, 10,
            '2099-01-01', 'draft', '{PERSON}', gen_random_uuid());",
        id("pty", "c")
    ));
    refused(
        world.as_module(&format!(
            "SELECT business.send_invoice('{account}', '{invoice}',
             sha256('l'), '000000000001', 'none', '{PERSON}')"
        )),
        "company is closing",
    );
}

// Verifies: BUS-074.
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_returned_before_it_is_booked_is_never_booked() {
    let world = World::pair().await;
    let (movement, wallet) = (id("mov", "a"), id("wal", "a"));
    let back = format!("SELECT business.return_payment('{movement}', 'back')");
    answered(world.as_module(&back), "NOTHING");
    let book = format!(
        "SELECT business.book_payment('{movement}', '{wallet}', 10, 'XAF', NULL,
         transaction_timestamp())"
    );
    answered(world.as_module(&book), "RETURNED");
    assert_eq!(world.one("SELECT count(*) FROM business.payment"), "0");
}

/// An approved order whose second vote a substitute cast for `h`, within these days.
async fn approved_by_substitute(to_date: &str) -> World {
    let world = World::pair().await;
    let (account, absent) = (id("biz", "a"), id("pty", "h"));
    let order_id = uuid(1);
    let creator = id("pty", "k");
    let mut rows = member("a", &absent, "active", false) + &member("a", &creator, "active", false);
    rows += &order(1, &creator, "approved", TWO);
    for (voter, seat, end) in [(PERSON, PERSON, "a"), (OTHER_PERSON, &*absent, "b")] {
        let _ = write!(
            rows,
            "INSERT INTO business.vote (order_id, content_version, party_id, seat, decision,
                approval_id, content_hash, cause_id)
             VALUES ('{order_id}', 1, '{voter}', '{seat}', 'approved', '{}', '{}',
                gen_random_uuid());",
            id("apr", end),
            "ab".repeat(32)
        );
    }
    let _ = write!(
        rows,
        "INSERT INTO business.substitution (account_id, from_party, to_party, from_date,
            to_date, cause_id)
         VALUES ('{account}', '{absent}', '{OTHER_PERSON}', '2020-01-01', '{to_date}',
            gen_random_uuid());"
    );
    world.seed(&rows);
    world
}

// Verifies: BUS-014.
#[tokio::test(flavor = "multi_thread")]
async fn a_substitute_whose_days_ended_does_not_count_at_the_release() {
    let release = |day: &str| format!("SELECT business.start_release('{}', '{day}')", uuid(1));
    let ended = approved_by_substitute("2020-01-02").await;
    // The day that the caller names does not bring the days back.
    let answer = ended.as_module(&release("2020-01-02")).unwrap();
    assert!(!answer.contains("approvals"), "{answer}");
    let state = "SELECT state || ' ' || release_started FROM business.orders";
    assert_eq!(ended.one(state), "waiting false");
    assert_eq!(
        ended.one("SELECT count(*) FROM business.vote WHERE NOT discarded"),
        "1"
    );
    let within = approved_by_substitute("2099-01-01").await;
    answered(within.as_module(&release("2026-12-01")), "approvals");
}

// Verifies: BUS-028.
#[tokio::test(flavor = "multi_thread")]
async fn a_later_day_named_by_the_caller_releases_nothing_early() {
    let world = approved_by_substitute("2099-01-01").await;
    world.seed("UPDATE business.orders SET execute_on = '2098-01-01';");
    let release = format!("SELECT business.start_release('{}', '2099-01-01')", uuid(1));
    let answer = world.as_module(&release).unwrap();
    assert!(!answer.contains("approvals"), "{answer}");
    assert_eq!(
        world.one("SELECT release_started FROM business.orders"),
        "f"
    );
}

// Verifies: BUS-030.
#[tokio::test(flavor = "multi_thread")]
async fn a_part_of_no_size_and_a_file_of_another_creator_are_refused() {
    let world = World::pair().await;
    refused(
        world.as_module("SELECT business.take_part('{\"position\":1,\"length\":-5}', '\\x00')"),
        "a part has a place and a size",
    );
    let (account, wallet) = (id("biz", "a"), id("wal", "a"));
    let file = id("blk", "a");
    world.seed(&format!(
        "ALTER TABLE business.file DISABLE TRIGGER USER;
         INSERT INTO business.file (id, account_id, creator_id, kind, format, state,
            source_wallet, file_hash, cause_id)
         VALUES ('{file}', '{account}', '{PERSON}', 'suppliers', 'template_csv', 'checked',
            '{wallet}', '{}', gen_random_uuid());
         ALTER TABLE business.file ENABLE TRIGGER USER;",
        "ab".repeat(32)
    ));
    let made = format!(
        "SELECT business.create_order('{{\"account\":\"{account}\",\
         \"creator\":\"{OTHER_PERSON}\",\"wallet\":\"{wallet}\",\"kind\":\"file\",\
         \"content_id\":\"{file}\"}}')"
    );
    answered(world.as_module(&made), "FORBIDDEN");
}
