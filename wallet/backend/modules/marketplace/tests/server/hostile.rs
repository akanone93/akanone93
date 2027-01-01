// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module taken over: every function and table that its roles may use has a word here,
//! and a hostile value is refused by the database itself.

use std::collections::BTreeSet;

use crate::world::{World, id};

/// Every function of the schema that a role of the module may execute.
const FUNCTIONS: &[(&str, &str)] = &[
    ("listing", "reads; the only source of the paid mark"),
    ("put_paid_place", "two staff, etag, no time in the past"),
    ("turn_place", "reads nothing"),
    (
        "account_closable",
        "reads; true only after the refund time with nothing open",
    ),
    ("add_key", "public key only, two persons, two live ones"),
    (
        "begin_end",
        "ended partners only, 14 to 180 days, never moves",
    ),
    ("close_referrals", "ends by the state of the two rewards"),
    ("closure_obligations", "reads what one person has"),
    ("confirm_deletion", "only the partner's own customer number"),
    ("destination", "reads the shop of a partner"),
    ("due_referrals", "window never below seven days"),
    ("due_steps", "reads rollouts that are due"),
    ("end_access", "ends scopes that the program names"),
    (
        "end_keys_due",
        "only after the refund time with nothing open",
    ),
    ("end_redemption", "once, only an answer that is known"),
    ("expire_points", "only lots past their time"),
    ("expire_requests", "only requests past their time"),
    ("finish_charge", "once, only an answer that is known"),
    ("finish_refund", "once, only an answer that is known"),
    (
        "finish_reward",
        "once, only from paying, only a known answer",
    ),
    ("finish_take", "once, only a known answer"),
    ("forget_calls", "only calls an hour old, which none takes"),
    ("forfeit_points", "the program says who leaves"),
    ("gate", "reads whether a mini app serves"),
    (
        "grant_benefits",
        "one row for a source, within budget and person limits",
    ),
    ("issue_coupons", "one code for a source and offer"),
    ("keep_answer", "one answer for a key"),
    ("levels_alert", "told once for a miss"),
    ("levels_missed", "reads"),
    ("link_mirror", "only for the first use of a referral"),
    ("link_referee", "once, never oneself"),
    ("link_source", "once for a link, never more than was paid"),
    ("lock_app", "locks a row"),
    ("lock_mandate", "locks a row"),
    ("lock_partner", "locks a row"),
    ("lock_request", "locks a row"),
    ("lock_shared", "reads scopes that serve now"),
    ("lock_stoppers", "locks rows"),
    ("lock_version", "locks a row"),
    ("make_code", "approved scopes of a serving app only"),
    ("make_referral_link", "one link for a person"),
    ("notice_expiring", "marks a lot once"),
    ("number_payer", "one number for a partner"),
    ("offer_now", "reads"),
    ("offered", "reads"),
    ("overdue_deletions", "only past the due time"),
    ("partner_apps", "reads"),
    ("partner_of_party", "reads"),
    ("partner_today", "reads"),
    ("pause_offer", "staff and reason"),
    ("put_campaign", "two members of staff"),
    (
        "qualify_referral",
        "amount, time and payee, no value missing",
    ),
    ("redeem_for", "held points only, once for a fee"),
    ("redemption_answered", "only an open redemption"),
    ("refuse_referral", "only a qualified one"),
    ("request_payment", "currency, limits and a serving app"),
    ("reserve_refund", "never above what was paid"),
    (
        "reward_referral",
        "both or neither, within the yearly number",
    ),
    ("serves", "reads"),
    ("settle_discount", "only at the known end of the payment"),
    ("start_marketing", "counts a try before it is made"),
    ("start_redemptions", "open ones only"),
    ("start_rewards", "due or unanswered ones only"),
    ("start_takes", "open ones only"),
    ("suspend_overdue", "past the review only"),
    ("take_call", "in time, live key, once"),
    ("take_charge", "within the mandate and the day"),
    ("take_key", "reads and locks a key"),
    ("try_coupon", "counts failures, at most twenty in an hour"),
    ("two_staff", "reads"),
    ("use_code", "once, by its own partner"),
    ("wind_down", "only a partner whose end has begun"),
];

/// Every table of the schema that a role of the module may write, with what it may do.
const TABLES: &[(&str, &str)] = &[
    // the time is stamped by the database.
    ("health_report", "i"),
    // of the kit.
    ("kit_deliveries", "i,u"),
    // of the kit.
    ("kit_inbox", "i,u"),
    // of the kit.
    ("kit_jobs", "i,u,d"),
    // of the kit.
    ("kit_outbox", "i,u,d"),
    // of the kit.
    ("kit_requests", "i,u,d"),
    // of the kit.
    ("kit_subjects", "i,u"),
    // guard: approved terms stay, ended stays ended.
    ("mandate", "i,u"),
    // the program says what was sent.
    ("marketing", "i,u"),
    // guard.
    ("mini_app", "i,u"),
    // the program says what a partner was told.
    ("notice", "i,u"),
    // who was told of an offer, once.
    ("offer_notice", "i"),
    // guard: two of the staff, no step skipped.
    ("partner", "i,u"),
    // taken calls only block repeats.
    ("partner_call", "i"),
    // guard: a key only ends or is used.
    ("partner_key", "u"),
    // guard: what was shown and each step stay.
    ("payment_request", "i,u"),
    // it only says that staff have to look.
    ("review_item", "i,u"),
    // test money only.
    ("test_customer", "i,u,d"),
    // guard: review by two, no step skipped.
    ("version", "i,u"),
];

fn refused(world: &World, statement: &str, text: &str) {
    let said = world.as_module(statement);
    assert!(
        said.as_ref().is_err_and(|error| error.contains(text)),
        "{statement}: {said:?}"
    );
}

// Verifies: MKT-074, MKT-083.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_is_unknown_frees_no_money() {
    let world = World::new().await;
    let (movement, other) = (id("mov", "0a"), id("mov", "0b"));
    let text = "an unknown answer decides nothing";
    for call in [
        format!("market.finish_reward('{movement}', NULL, 365, '{other}')"),
        format!("market.finish_take('{movement}', NULL)"),
        format!("market.end_redemption('{movement}', NULL, '{other}')"),
        format!("market.finish_charge('{movement}', NULL, 0, 'XAF')"),
        format!("market.finish_refund('{movement}', NULL, 0, 'XAF')"),
    ] {
        refused(&world, &format!("SELECT * FROM {call}"), text);
    }
}

// Verifies: MKT-043, MKT-052, MKT-070, MKT-113.
#[tokio::test(flavor = "multi_thread")]
async fn a_missing_value_passes_no_check() {
    let world = World::new().await;
    world.payments("paid");
    world.mandates(500);
    let (partner, person) = (id("ptn", "0a"), kit_contract::testing::PERSON);
    let (mandate, request) = (id("mnd", "0a"), id("req", "0a"));
    let movement = id("mov", "0z");
    let at = "'2026-12-01T09:00:00Z'";
    for call in [
        format!("market.take_charge('{mandate}', '{partner}', '{movement}', 'r1', 5, NULL)"),
        format!("market.take_charge('{mandate}', '{partner}', '{movement}', 'r1', NULL, 'XAF')"),
        format!(
            "market.reserve_refund('{request}', '{partner}', '{movement}', 'c',
                '00000000-0000-4000-8000-000000000001', 5, NULL)"
        ),
        format!(
            "market.grant_benefits('{{}}', '{{}}', '{person}', NULL, '{movement}', 5, 'XAF',
                0, {at}, NULL, '{{}}', '{{}}')"
        ),
        format!(
            "market.issue_coupons('{{}}', '{{}}', '{person}', 'x', '{movement}', 0, 'XAF',
                {at}, NULL, '{{}}', '{{}}')"
        ),
        format!(
            "market.qualify_referral('{person}', '{person}', '{movement}', NULL, 'XAF', 100,
                'XAF', 30, {at})"
        ),
    ] {
        refused(
            &world,
            &format!("SELECT * FROM {call}"),
            "a value is missing",
        );
    }
}

// Verifies: MKT-113. A lapse is final, so no window shorter than the least applies.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_program_lapses_no_referral_early() {
    let world = World::new().await;
    let (one, two) = (id("pty", "0a"), id("pty", "0b"));
    world.seed(
        "market.referral_link",
        &format!(
            "INSERT INTO market.referral_link VALUES ('{one}', '0123456789abcdef',
                gen_random_uuid())"
        ),
    );
    world.seed(
        "market.referral",
        &format!(
            "INSERT INTO market.referral (referrer_id, referee_id, cause_id)
             VALUES ('{one}', '{two}', gen_random_uuid())"
        ),
    );
    world
        .as_module("SELECT * FROM market.due_referrals(-1000, 10)")
        .unwrap();
    assert_eq!(world.one("SELECT state FROM market.referral"), "linked");
}

// Verifies: MKT-001, MKT-014. A new function or right of the roles needs a word above.
#[tokio::test(flavor = "multi_thread")]
async fn every_right_of_the_roles_has_a_word() {
    let world = World::empty().await;
    let functions = world.one(
        "SELECT DISTINCT p.proname FROM pg_proc AS p
         JOIN pg_namespace AS n ON n.oid = p.pronamespace
         WHERE n.nspname = 'market' AND (has_function_privilege('market_write', p.oid, 'EXECUTE')
             OR has_function_privilege('market_read', p.oid, 'EXECUTE'))
         ORDER BY 1",
    );
    let tables = world.one(
        "SELECT c.relname || ':' || concat_ws(',',
             CASE WHEN has_any_column_privilege(r.role, c.oid, 'INSERT') THEN 'i' END,
             CASE WHEN has_any_column_privilege(r.role, c.oid, 'UPDATE') THEN 'u' END,
             CASE WHEN has_table_privilege(r.role, c.oid, 'DELETE') THEN 'd' END,
             CASE WHEN has_table_privilege(r.role, c.oid, 'TRUNCATE') THEN 't' END,
             CASE WHEN r.role = 'market_read' THEN 'READER' END)
         FROM pg_class AS c JOIN pg_namespace AS n ON n.oid = c.relnamespace,
             (VALUES ('market_write'), ('market_read')) AS r (role)
         WHERE n.nspname = 'market' AND c.relkind IN ('r', 'v', 'p', 'm')
             AND (has_any_column_privilege(r.role, c.oid, 'INSERT')
                 OR has_any_column_privilege(r.role, c.oid, 'UPDATE')
                 OR has_table_privilege(r.role, c.oid, 'DELETE')
                 OR has_table_privilege(r.role, c.oid, 'TRUNCATE'))
         ORDER BY 1",
    );
    let found: BTreeSet<&str> = functions.lines().collect();
    let known: BTreeSet<&str> = FUNCTIONS.iter().map(|f| f.0).collect();
    assert_eq!(found, known);
    let found: BTreeSet<String> = tables.lines().map(str::to_owned).collect();
    let known: BTreeSet<String> = TABLES.iter().map(|t| format!("{}:{}", t.0, t.1)).collect();
    assert_eq!(found, known);
}

// Verifies: MKT-042, MKT-052, MKT-033, MKT-036. Another partner's object, the largest and a
// negative amount, and a second time.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_of_another_partner_or_beyond_the_limit_gives_nothing() {
    let world = World::new().await;
    world.payments("paid");
    world.mandates(500);
    world.seed(
        "market.access_code",
        &format!(
            "INSERT INTO market.access_code (code_hash, party_id, partner_id, mini_app_id,
                version, scopes, request_key, content, expires_at, cause_id)
             VALUES (encode(sha256('tok-1'), 'hex'), '{}', '{}', '{}', 1, '{{name}}',
                '00000000-0000-4000-8000-000000000999', repeat('a', 64),
                transaction_timestamp() + interval '1 hour', gen_random_uuid())",
            kit_contract::testing::PERSON,
            id("ptn", "0a"),
            id("mna", "0a"),
        ),
    );
    let (partner, other) = (id("ptn", "0a"), id("ptn", "0g"));
    let (mandate, request) = (id("mnd", "0a"), id("req", "0a"));
    let movement = id("mov", "0z");
    let key = "'00000000-0000-4000-8000-000000000001'";
    let max = i64::MAX;
    let code = "encode(sha256('tok-1'), 'hex')";
    for (call, answer) in [
        (
            format!("market.take_charge('{mandate}', '{other}', '{movement}', 'r', 5, 'XAF')"),
            "NOT_FOUND",
        ),
        (
            format!(
                "market.take_charge('{mandate}', '{partner}', '{movement}', 'r', {max}, 'XAF')"
            ),
            "LIMIT",
        ),
        (
            format!("market.take_charge('{mandate}', '{partner}', '{movement}', 'r', -5, 'XAF')"),
            "LIMIT",
        ),
        (
            format!(
                "market.reserve_refund('{request}', '{other}', '{movement}', 'c', {key}, 5, 'XAF')"
            ),
            "NOT_FOUND",
        ),
        (
            format!(
                "market.reserve_refund('{request}', '{partner}', '{movement}', 'c', {key}, {max}, 'XAF')"
            ),
            "NOT_POSSIBLE",
        ),
        (
            format!(
                "market.reserve_refund('{request}', '{partner}', '{movement}', 'c', {key}, 0, 'XAF')"
            ),
            "NOT_POSSIBLE",
        ),
        (format!("market.use_code({code}, '{other}')"), "INVALID"),
        (format!("market.use_code({code}, '{partner}')"), "OK"),
        (format!("market.use_code({code}, '{partner}')"), "REUSED"),
    ] {
        let said = world
            .as_module(&format!("SELECT outcome FROM {call}"))
            .unwrap();
        assert!(said.lines().any(|line| line == answer), "{call}: {said}");
    }
}

// Verifies: MKT-123. The database itself ends the refunds of an ended partner.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_program_refunds_nothing_after_the_end_of_a_partnership() {
    let world = World::new().await;
    world.payments("paid");
    let (partner, request) = (id("ptn", "0a"), id("req", "0a"));
    world.seed(
        "market.partner",
        &format!("UPDATE market.partner SET state = 'ended' WHERE id = '{partner}'"),
    );
    let refund = format!(
        "SELECT outcome FROM market.reserve_refund('{request}', '{partner}', '{}', 'c',
            '00000000-0000-4000-8000-000000000001', 5, 'XAF')",
        id("mov", "0z")
    );
    // No time for refunds was begun, so none is known.
    refused(&world, &refund, "the time for refunds has passed");
    world
        .as_module(&format!("SELECT market.begin_end('{partner}', 60)"))
        .unwrap();
    world.seed(
        "market.partner_end",
        "UPDATE market.partner_end SET refund_until = transaction_timestamp()",
    );
    refused(&world, &refund, "WC003: the time for refunds has passed");
}
