// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Two parts at the same moment, and the trial of rules against what an order really asks for.

use std::fmt::Write as _;
use std::thread;

use kit_contract::testing::{COMPANY, OTHER_PERSON, PERSON};

use crate::world::{TWO, World, company, id, member, order, uuid};

/// Both statements as the role of the module, at the same moment.
fn at_once(world: &World, first: String, second: String) -> [Result<String, String>; 2] {
    let spawn = |statement: String| {
        let world = world.clone();
        thread::spawn(move || world.as_module(&statement))
    };
    let (one, two) = (spawn(first), spawn(second));
    [one.join().unwrap(), two.join().unwrap()]
}

/// An approved order of company `a` by `k`, with the votes of the two administrators.
async fn approved() -> World {
    let world = World::pair().await;
    let creator = id("pty", "k");
    let mut rows = member("a", &creator, "active", false) + &order(1, &creator, "approved", TWO);
    for (voter, end) in [(PERSON, "a"), (OTHER_PERSON, "b")] {
        let _ = write!(
            rows,
            "INSERT INTO business.vote (order_id, content_version, party_id, seat, decision,
                approval_id, content_hash, cause_id)
             VALUES ('{}', 1, '{voter}', '{voter}', 'approved', '{}', '{}',
                gen_random_uuid());",
            uuid(1),
            id("apr", end),
            "ab".repeat(32)
        );
    }
    world.seed(&rows);
    world
}

const ORDER: &str = "SELECT state || ' ' || release_started FROM business.orders";

// Verifies: BUS-003, BUS-008.
#[tokio::test(flavor = "multi_thread")]
async fn a_voter_who_is_suspended_or_lowered_while_the_order_is_released() {
    let account = id("biz", "a");
    let release = format!("SELECT business.start_release('{}', current_date)", uuid(1));
    let suspend =
        format!("SELECT business.suspend_member('{account}', '{PERSON}', '{OTHER_PERSON}')");
    let world = approved().await;
    let [released, suspended] = at_once(&world, release.clone(), suspend.clone());
    suspended.unwrap();
    // Whichever came first: an order never leaves with a vote that no longer counts.
    let left = released.unwrap().contains("approvals");
    assert_eq!(
        world.one(ORDER),
        if left {
            "approved true"
        } else {
            "waiting false"
        }
    );
    // Suspended first: nothing leaves.
    let world = approved().await;
    world.as_module(&suspend).unwrap();
    assert!(!world.as_module(&release).unwrap().contains("approvals"));
    assert_eq!(world.one(ORDER), "waiting false");
    // Lowered in rights first: the same.
    let world = approved().await;
    world.as_module("SELECT 1").unwrap();
    world.seed(&format!(
        "ALTER TABLE business.member ENABLE TRIGGER member_lost;
         UPDATE business.member SET rights = '[]', cause_id = gen_random_uuid()
         WHERE party_id = '{OTHER_PERSON}';"
    ));
    assert!(!world.as_module(&release).unwrap().contains("approvals"));
}

// Verifies: BUS-007.
#[tokio::test(flavor = "multi_thread")]
async fn a_company_suspended_while_its_order_is_released() {
    let account = id("biz", "a");
    let release = format!("SELECT business.start_release('{}', current_date)", uuid(1));
    let suspend = format!(
        "SELECT business.set_status('{account}', true, '{}', NULL)",
        id("stf", "a")
    );
    let world = approved().await;
    let [released, suspended] = at_once(&world, release.clone(), suspend.clone());
    suspended.unwrap();
    let left = released.unwrap().contains("approvals");
    assert_eq!(world.one(ORDER), format!("approved {left}"));
    let world = approved().await;
    world.as_module(&suspend).unwrap();
    assert!(!world.as_module(&release).unwrap().contains("approvals"));
    assert_eq!(world.one(ORDER), "approved false");
}

fn book(movement: &str, amount: i64, currency: &str) -> String {
    format!(
        "SELECT business.book_payment('{}', '{}', {amount}, '{currency}', 'AAAAAAAAAAA1',
         transaction_timestamp())",
        id("mov", movement),
        id("wal", "a")
    )
}

/// A sent invoice of company `a` over 100.
async fn invoiced() -> World {
    let world = World::pair().await;
    let (invoice, account) = (id("inv", "a"), id("biz", "a"));
    world.seed(&format!(
        "INSERT INTO business.invoice (id, account_id, wallet_id, series, number, reference,
            customer_ref, lines, currency, net, tax, gross, due_date, state, created_by,
            cause_id)
         VALUES ('{invoice}', '{account}', '{}', 'A', 1, 'AAAAAAAAAAA1', '{}', '[{{}}]',
            'XAF', 100, 0, 100, '2099-01-01', 'sent', '{PERSON}', gen_random_uuid());
         INSERT INTO business.reference (account_id, reference, invoice_id, cause_id)
         VALUES ('{account}', 'AAAAAAAAAAA1', '{invoice}', gen_random_uuid());",
        id("wal", "a"),
        id("pty", "c")
    ));
    world
}

const INVOICE: &str = "SELECT state || ' ' || paid FROM business.invoice";

// Verifies: BUS-073, BUS-074.
#[tokio::test(flavor = "multi_thread")]
async fn an_invoice_paid_twice_late_in_another_currency_and_taken_back() {
    let world = invoiced().await;
    // The same movement twice at once counts once.
    for done in at_once(&world, book("a", 100, "XAF"), book("a", 100, "XAF")) {
        done.unwrap();
    }
    assert_eq!(world.one(INVOICE), "paid 100");
    // A second payment is kept beside the first.
    world.as_module(&book("b", 100, "XAF")).unwrap();
    assert_eq!(world.one(INVOICE), "paid 200");
    // Another currency is never booked to it.
    let other = world.as_module(&book("c", 100, "USD")).unwrap();
    assert!(other.contains("UNMATCHED"), "{other}");
    // Taken back after it was closed: what is open is open again.
    for movement in ["a", "b"] {
        let back = format!(
            "SELECT business.return_payment('{}', 'back')",
            id("mov", movement)
        );
        for done in at_once(&world, back.clone(), back.clone()) {
            done.unwrap();
        }
    }
    assert_eq!(world.one(INVOICE), "sent 0");
    assert_eq!(
        world.one("SELECT closed_at IS NULL FROM business.invoice"),
        "t"
    );
    // A payment and its return at once end with nothing paid.
    let back = format!("SELECT business.return_payment('{}', 'x')", id("mov", "d"));
    for done in at_once(&world, book("d", 100, "XAF"), back) {
        done.unwrap();
    }
    assert_eq!(world.one(INVOICE), "sent 0");
}

// Verifies: BUS-082.
#[tokio::test(flavor = "multi_thread")]
async fn a_line_paid_while_it_is_removed() {
    let world = World::pair().await;
    let (collection, account, payer) = (uuid(3), id("biz", "a"), id("pty", "c"));
    world.seed(&format!(
        "INSERT INTO business.collection (id, account_id, wallet_id, title_ref, currency,
            state, created_by, cause_id)
         VALUES ('{collection}', '{account}', '{}', '{}', 'XAF', 'open', '{PERSON}',
            gen_random_uuid());
         INSERT INTO business.line (collection_id, line, account_id, payer_ref, amount,
            reference, cause_id)
         VALUES ('{collection}', 1, '{account}', '{payer}', 100, 'AAAAAAAAAAA1',
            gen_random_uuid());
         INSERT INTO business.reference (account_id, reference, collection_id, line, cause_id)
         VALUES ('{account}', 'AAAAAAAAAAA1', '{collection}', 1, gen_random_uuid());",
        id("wal", "a"),
        id("nte", "a")
    ));
    let remove = format!(
        "SELECT business.change_collection('{account}', '{collection}',
         '[{{\"line\":1,\"remove\":true,\"payer\":\"{payer}\"}}]', '{PERSON}')"
    );
    let [paid, removed] = at_once(&world, book("a", 100, "XAF"), remove);
    let (paid, removed) = (paid.unwrap(), removed.unwrap());
    let line = world.one("SELECT removed || ' ' || paid FROM business.line");
    if paid.contains("UNMATCHED") {
        assert_eq!(line, "true 0", "{removed}");
    } else {
        assert_eq!(line, "false 100", "{removed}");
        assert!(!removed.contains("\"OK\""), "{removed}");
    }
}

/// Numbers that differ and are the same in every run.
struct Draw(u64);

impl Draw {
    fn below(&mut self, bound: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % bound
    }

    fn rule(&mut self) -> String {
        let total = 1 + self.below(3);
        let mut rule = format!(r#"{{"requiredTotal":{total}"#);
        if self.below(2) == 0 {
            let kinds = [r#"["T1"]"#, r#"["T2"]"#, r#"["T1","T2"]"#];
            let kind = kinds[usize::try_from(self.below(3)).unwrap()];
            let _ = write!(rule, r#","paymentTypes":{kind}"#);
        }
        for (key, low) in [("amountFrom", 100), ("amountTo", 1000)] {
            if self.below(3) == 0 {
                let units = low + self.below(3) * 100;
                let _ = write!(
                    rule,
                    r#","{key}":{{"currencyCode":"XAF","minorUnits":"{units}"}}"#
                );
            }
        }
        if self.below(4) == 0 {
            rule.push_str(r#","newSupplier":"BUSINESS_CHOICE_YES""#);
        }
        rule + "}"
    }
}

// Verifies: BUS-025.
#[tokio::test(flavor = "multi_thread")]
async fn the_trial_names_the_fewest_persons_that_an_order_really_asks_for() {
    let world = World::pair().await;
    let (account, wallet) = (id("biz", "a"), id("wal", "a"));
    let mut draw = Draw(1);
    for case in 0..24_u32 {
        let count = draw.below(4);
        let rules: Vec<String> = (0..count).map(|_| draw.rule()).collect();
        let rules = format!("[{}]", rules.join(","));
        let mode = if case % 8 == 7 {
            "single_owner"
        } else {
            "team"
        };
        world.seed(&format!(
            "UPDATE business.account SET mode = '{mode}', rules_version = {v};
             INSERT INTO business.rule_set (account_id, version, rules, content_hash, cause_id)
             VALUES ('{account}', {v}, '{rules}', '{}', gen_random_uuid());",
            "ab".repeat(32),
            v = case + 1
        ));
        // For each band of the trial, the least that a new order of any type and supplier asks.
        let compare = format!(
            "WITH bands AS MATERIALIZED (SELECT (b -> 'amountFrom' ->> 'minorUnits')::bigint
                    AS low, (b ->> 'smallestPersons')::int AS shown
                FROM jsonb_array_elements(business.try_rules('{account}', '{rules}', '[]',
                    'XAF') -> 'bands') AS b),
            asked AS MATERIALIZED (SELECT low, shown, business.create_order(jsonb_build_object(
                    'id', gen_random_uuid(), 'account', '{account}', 'creator', '{PERSON}',
                    'kind', 'payment', 'service', 'payments', 'wallet', '{wallet}',
                    'content_id', 'mov_' || lpad(({case} * 1000 + row_number() OVER ())::text,
                        26, '0'),
                    'amount', low::text, 'currency', 'XAF', 'type', t.type,
                    'new_supplier', n.fresh, 'hash', repeat('a', 64), 'urgent', false,
                    'lifetime', 3600)) AS made
                FROM bands, (VALUES ('T1'), ('T2'), ('T3')) AS t (type),
                    (VALUES (false), (true)) AS n (fresh))
            SELECT 'bands:' || count(*) || ' wrong:' || count(*) FILTER (WHERE shown <> real)
                || ' ' || coalesce(string_agg(low || '=' || shown || '/' || real, ',')
                    FILTER (WHERE shown <> real), '')
            FROM (SELECT low, shown, CASE WHEN '{mode}' = 'single_owner'
                    THEN min((made -> 'requirement' ->> 'total')::int)
                    ELSE 1 + min((made -> 'requirement' ->> 'total')::int) END AS real
                FROM asked GROUP BY low, shown) AS x"
        );
        let found = world.as_module(&compare).unwrap();
        assert!(
            found.contains("wrong:0") && !found.contains("bands:0"),
            "{mode} {rules}: {found}"
        );
    }
}

// Verifies: BUS-025.
#[tokio::test(flavor = "multi_thread")]
async fn the_trial_takes_the_largest_amount() {
    let world = World::empty().await;
    world.seed(&company("a", COMPANY, "team", &[PERSON]));
    let rules = r#"[{"requiredTotal":1,"amountTo":{"currencyCode":"XAF",
        "minorUnits":"9223372036854775807"}}]"#;
    let done = world.as_module(&format!(
        "SELECT business.try_rules('{}', '{rules}', '[]', 'XAF')",
        id("biz", "a")
    ));
    assert!(done.unwrap().contains("smallestPersons"));
}

// Verifies: BUS-045.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_stopped_while_its_results_arrive() {
    let world = World::pair().await;
    let (file, account, wallet) = (id("blk", "a"), id("biz", "a"), id("wal", "a"));
    let hash = "ab".repeat(32);
    let mut rows = format!(
        "ALTER TABLE business.file DISABLE TRIGGER USER;
         INSERT INTO business.file (id, account_id, creator_id, kind, format, state,
            source_wallet, currency, number, total_minor, file_hash, content_hash, cause_id)
         VALUES ('{file}', '{account}', '{PERSON}', 'suppliers', 'template_csv', 'executing',
            '{wallet}', 'XAF', 2, 20, '{hash}', '{hash}', gen_random_uuid());
         ALTER TABLE business.file ENABLE TRIGGER USER;"
    );
    for row in [1, 2] {
        let _ = write!(
            rows,
            "INSERT INTO business.file_line (file_id, row_no, target_id, target_hash,
                amount_minor, verdict, state, cause_id)
             VALUES ('{file}', {row}, '{}', '{hash}', 10, 'good', 'sending',
                gen_random_uuid());",
            id("xac", "a")
        );
    }
    let _ = write!(
        rows,
        "INSERT INTO business.orders (id, account_id, creator_id, kind, service, content_id,
            wallet_id, amount_minor, currency, new_supplier, content_hash, requirement, state,
            urgent, expires_at, release_started, handed, cause_id)
         VALUES ('{}', '{account}', '{PERSON}', 'file', 'files', '{file}', '{wallet}', 20,
            'XAF', false, '{hash}', '{TWO}', 'executing', false,
            transaction_timestamp() + interval '1 day', true, true, gen_random_uuid());",
        uuid(1)
    );
    world.seed(&format!(
        "ALTER TABLE business.file_line DISABLE TRIGGER USER; {rows}
         ALTER TABLE business.file_line ENABLE TRIGGER USER;"
    ));
    // As `StopFile` does it, in one transaction.
    let stop = format!(
        "SELECT business.stop_file('{account}', '{file}', '{{1,2}}');
         SELECT business.finish_file('{file}')"
    );
    let result = format!(
        "SELECT business.line_result('{file}', 1, 'completed', '{}', NULL)",
        id("mov", "a")
    );
    let [stopped, told] = at_once(&world, stop, result);
    told.unwrap();
    stopped.unwrap();
    // Row 1 is what came first and stays so; row 2 was never sent; the order has ended.
    let lines = world.one("SELECT string_agg(state, ',' ORDER BY row_no) FROM business.file_line");
    assert!(
        lines == "completed,cancelled" || lines == "cancelled,cancelled",
        "{lines}"
    );
    let ended =
        world.one("SELECT (SELECT state FROM business.file) || ' ' || state FROM business.orders");
    if lines == "completed,cancelled" {
        assert_eq!(ended, "stopped done");
    } else {
        assert!(ended.starts_with("stopped "), "{ended}");
    }
}
