// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Paid places and the order of the list.

use std::sync::Arc;

use kit_contract::testing::Ask;
use kit_contract::{Approval, Caller};
use kit_ids::{Instant, SeededRandom};
use marketplace::{MarketModule, RankingFact, RankingRule, Settings};
use serde_json::{Value, json};

use crate::world::{World, caller, id, operation, settings};

const FAR: &str = "2099-01-01T00:00:00.000Z";

/// The same world with other settings.
fn with(world: &mut World, change: impl FnOnce(&mut Settings)) {
    let mut settings = settings();
    change(&mut settings);
    let random = Arc::new(SeededRandom::new(7));
    let (outside, company) = (world.others.clone(), world.others.clone());
    let clock = world.clock.clone();
    world.module = MarketModule::new(clock, random, settings, outside, company).unwrap();
}

async fn list(world: &World, key: u32, request: Value, signed_in: bool) -> Value {
    let mut ask = caller("ListMiniApps", Caller::Customer);
    if signed_in {
        ask = ask.showing(&[Approval::Session]);
    }
    world.ask(&ask, "ListMiniApps", key, request).await.unwrap()
}

/// The entries as their last two characters, a paid one with a star.
fn marks(answer: &Value) -> Vec<String> {
    let apps = answer["miniApps"].as_array().cloned().unwrap_or_default();
    apps.iter()
        .map(|a| {
            let id = a["miniAppId"].as_str().unwrap();
            let star = if a["paid"] == true { "*" } else { "" };
            format!("{}{star}", &id[id.len() - 2..])
        })
        .collect()
}

async fn shown(world: &World, key: u32) -> Vec<String> {
    marks(&list(world, key, json!({}), false).await)
}

fn place(end: &str, etag: u32) -> Value {
    json!({ "miniAppId": id("mna", end), "endsAt": FAR, "etag": etag, "reasonCode": "sold" })
}

async fn put(world: &World, key: u32, request: Value) -> Result<Value, String> {
    world.staff_do("PutPaidPlace", key, request).await
}

fn code(done: Result<Value, String>) -> String {
    done.err().unwrap_or_else(|| "done".to_owned())
}

// Verifies: MKT-060.
#[tokio::test(flavor = "multi_thread")]
async fn a_paid_place_stands_first_and_is_marked_with_and_without_a_sign_in() {
    let world = World::new().await;
    assert_eq!(shown(&world, 1).await, ["0a", "0g"]);
    let set = put(&world, 2, place("0g", 0)).await.unwrap();
    assert_eq!(set["etag"], 1);
    assert_eq!(set["endsAt"], FAR);
    // A repeat of the key gives the first answer and changes nothing.
    assert_eq!(put(&world, 2, place("0g", 0)).await.unwrap(), set);
    let anonymous = list(&world, 3, json!({}), false).await;
    assert_eq!(marks(&anonymous), ["0g*", "0a"]);
    assert_eq!(anonymous["rankingRule"], "listed");
    world.others.said().age = Some(30);
    assert_eq!(
        marks(&list(&world, 4, json!({}), true).await),
        ["0g*", "0a"]
    );
    // The staff read the place and its etag; the partner reads none.
    let body = json!({ "partnerId": id("ptn", "0g") });
    let staff = world.staff_do("GetPartner", 5, body.clone()).await.unwrap();
    assert_eq!(staff["paidPlaces"][0]["etag"], 1);
    assert_eq!(staff["paidPlaces"][0]["miniAppId"], id("mna", "0g"));
    world.as_second_partner();
    let own = world.partner_does("GetPartner", 6, body).await.unwrap();
    assert_eq!(own["paidPlaces"], Value::Null);
}

// Verifies: MKT-060.
#[tokio::test(flavor = "multi_thread")]
async fn a_place_gives_nothing_once_it_ended_or_its_mini_app_is_not_offered() {
    let mut world = World::new().await;
    put(&world, 1, place("0g", 0)).await.unwrap();
    let set = |change: &str| {
        let change = format!("UPDATE market.paid_place SET {change}");
        world.seed("market.paid_place", &change);
    };
    set("starts_at = now() + interval '1 hour', ends_at = now() + interval '2 hours'");
    assert_eq!(shown(&world, 2).await, ["0a", "0g"], "not begun");
    set("starts_at = now() - interval '2 hours', ends_at = now() - interval '1 hour'");
    assert_eq!(shown(&world, 3).await, ["0a", "0g"], "over");
    set("ends_at = now() + interval '1 hour'");
    assert_eq!(shown(&world, 4).await, ["0g*", "0a"]);
    world.seed("market.version", "UPDATE market.version SET age_limit = 18");
    world.others.said().age = Some(16);
    assert_eq!(marks(&list(&world, 5, json!({}), true).await), [""; 0]);
    world.seed("market.version", "UPDATE market.version SET age_limit = 0");
    let stop = "UPDATE market.mini_app SET stoppers = '{system}' WHERE id LIKE '%0g'";
    world.seed("market.mini_app", stop);
    assert_eq!(shown(&world, 6).await, ["0a"], "stopped");
    let resume = "UPDATE market.mini_app SET stoppers = '{}' WHERE id LIKE '%0g'";
    world.seed("market.mini_app", resume);
    let suspend = "UPDATE market.partner SET state = 'suspended', stoppers = '{system}'
         WHERE id LIKE '%0g'";
    world.seed("market.partner", suspend);
    assert_eq!(shown(&world, 7).await, ["0a"], "suspended");
    let restore = "UPDATE market.partner SET state = 'active', stoppers = '{}'";
    world.seed("market.partner", restore);
    assert_eq!(shown(&world, 8).await, ["0g*", "0a"]);
    with(&mut world, |s| s.paid_places_max = 0);
    assert_eq!(shown(&world, 9).await, ["0a", "0g"], "switched off");
}

// Verifies: MKT-060.
#[tokio::test(flavor = "multi_thread")]
async fn a_place_is_ended_and_changed_only_by_its_etag_and_never_in_the_past() {
    let world = World::new().await;
    let with_field = |field: &str, value: Value| {
        let mut body = place("0g", 0);
        body[field] = value;
        body
    };
    let past = json!("2000-01-01T00:00:00.000Z");
    let refused = [
        (with_field("endsAt", past.clone()), "WLT-0002"),
        (with_field("startsAt", past.clone()), "WLT-0002"),
        (
            with_field("startsAt", json!("2099-06-01T00:00:00.000Z")),
            "WLT-0002",
        ),
        (with_field("endNow", json!(true)), "WLT-0002"),
        (with_field("category", json!("travel")), "WLT-0002"),
        (with_field("etag", json!(1)), "WLT-0006"),
        (place("0h", 0), "WLT-2225"),
        (place("0k", 0), "WLT-2200"),
    ];
    for (key, (body, expected)) in (1..).zip(refused) {
        assert_eq!(
            code(put(&world, key, body.clone()).await),
            expected,
            "{body}"
        );
    }
    assert_eq!(world.one("SELECT count(*) FROM market.paid_place"), "0");
    let first = put(&world, 20, place("0g", 0)).await.unwrap();
    // A second place over the first, and a change by an old etag.
    assert_eq!(code(put(&world, 21, place("0g", 0)).await), "WLT-0006");
    let longer = put(&world, 22, place("0g", 1)).await.unwrap();
    assert_eq!(
        longer["startsAt"], first["startsAt"],
        "a running place keeps its start"
    );
    let end = |etag: u32| {
        json!({ "miniAppId": id("mna", "0g"), "endNow": true, "etag": etag,
            "reasonCode": "ended" })
    };
    assert_eq!(code(put(&world, 23, end(1)).await), "WLT-0006");
    assert_eq!(shown(&world, 24).await, ["0g*", "0a"]);
    // A stopped mini app gets no new place, but its place can be ended.
    let stop = "UPDATE market.mini_app SET stoppers = '{system}' WHERE id LIKE '%0g'";
    world.seed("market.mini_app", stop);
    assert_eq!(code(put(&world, 25, place("0g", 2)).await), "WLT-2203");
    assert_eq!(put(&world, 26, end(2)).await.unwrap()["etag"], 3);
    let resume = "UPDATE market.mini_app SET stoppers = '{}'";
    world.seed("market.mini_app", resume);
    assert_eq!(shown(&world, 27).await, ["0a", "0g"]);
    assert_eq!(
        code(put(&world, 28, end(3)).await),
        "WLT-0006",
        "nothing runs"
    );
}

// Verifies: MKT-060.
#[tokio::test(flavor = "multi_thread")]
async fn no_partner_and_no_program_alone_writes_a_place() {
    let world = World::new().await;
    assert!(Ask::new(operation("PutPaidPlace"), Caller::Partner).is_none());
    assert!(Ask::new(operation("PutPaidPlace"), Caller::Customer).is_none());
    let alone = caller("PutPaidPlace", Caller::Staff).showing(&[Approval::Reason]);
    let done = world.ask(&alone, "PutPaidPlace", 1, place("0g", 0)).await;
    assert_eq!(code(done), "WLT-0012");
    let (app, one, two) = (id("mna", "0g"), id("stf", "0m"), id("stf", "0n"));
    let call = |first: &str, second: &str| {
        format!(
            "SELECT outcome FROM market.put_paid_place('{app}', '', NULL, '{FAR}', false, 0,
                '{first}', {second}, 'sold')"
        )
    };
    let insert = format!(
        "INSERT INTO market.paid_place (mini_app_id, category, starts_at, ends_at, etag, set_by,
            set_second, reason_code)
         VALUES ('{app}', '', now(), '{FAR}', 1, '{one}', '{two}', 'sold')"
    );
    let two_needed = "WC003: needs two staff members";
    let refused = [
        (call(&one, &format!("'{one}'")), two_needed),
        (call(&one, "NULL"), two_needed),
        (call(&one, &format!("'{}'", id("ptn", "0g"))), two_needed),
        (insert, "42501"),
        (
            "UPDATE market.paid_place SET ends_at = now()".to_owned(),
            "42501",
        ),
        ("DELETE FROM market.paid_place".to_owned(), "42501"),
    ];
    for (statement, expected) in refused {
        let done = world.as_module(&statement).unwrap_err();
        assert!(done.contains(expected), "{statement}: {done}");
    }
    let done = world.as_module(&call(&one, &format!("'{two}'"))).unwrap();
    assert!(done.contains("DONE"), "{done}");
}

// Verifies: MKT-060.
#[tokio::test(flavor = "multi_thread")]
async fn a_place_counts_in_its_own_list_and_in_a_search_only_where_it_matches() {
    let world = World::new().await;
    let travel = "UPDATE market.version SET categories = '{travel}' WHERE state = 'live'";
    world.seed("market.version", travel);
    let mut body = place("0g", 0);
    body["category"] = json!("travel");
    put(&world, 1, body).await.unwrap();
    assert_eq!(shown(&world, 2).await, ["0a", "0g"]);
    let category = list(&world, 3, json!({ "category": "travel" }), false).await;
    assert_eq!(marks(&category), ["0g*", "0a"]);
    put(&world, 4, place("0g", 0)).await.unwrap();
    let names = [
        (kit_contract::testing::COMPANY, "Alpha"),
        (kit_contract::testing::OTHER_PERSON, "Beta"),
    ];
    for (party, name) in names {
        world
            .others
            .said()
            .names
            .insert(party.to_owned(), name.to_owned());
    }
    let found = list(&world, 5, json!({ "search": "alph" }), false).await;
    assert_eq!(
        marks(&found),
        ["0a"],
        "a paid place that does not match is not shown"
    );
    let found = list(&world, 6, json!({ "search": "bet" }), false).await;
    assert_eq!(marks(&found), ["0g*"]);
}

// Verifies: MKT-060.
#[tokio::test(flavor = "multi_thread")]
async fn places_above_the_bound_take_turns_and_each_as_often() {
    let world = World::new().await;
    let unfair = world.one(
        "SELECT count(*) FROM (
            SELECT n, m, r, count(*) FILTER (WHERE market.turn_place(r, n, m, t) < m) AS times
            FROM generate_series(1, 7) AS n, generate_series(1, 3) AS m,
                generate_series(0, n - 1) AS r, generate_series(0, n - 1) AS t
            GROUP BY n, m, r) AS s
         WHERE s.times <> least(s.m, s.n)",
    );
    assert_eq!(unfair, "0");
    put(&world, 1, place("0a", 0)).await.unwrap();
    put(&world, 2, place("0g", 0)).await.unwrap();
    let hour = world.one("SELECT floor(extract(epoch FROM now()) / 3600)::bigint % 2");
    let first = shown(&world, 3).await;
    let again = world.one("SELECT floor(extract(epoch FROM now()) / 3600)::bigint % 2");
    if hour == again {
        let expected = if hour == "0" {
            ["0a*", "0g"]
        } else {
            ["0g*", "0a"]
        };
        assert_eq!(first, expected);
    }
}

// Verifies: MKT-060.
#[tokio::test(flavor = "multi_thread")]
async fn the_order_is_the_published_rule_in_force_and_the_answer_names_it() {
    let mut world = World::new().await;
    let newer = "UPDATE market.mini_app SET created_at = now() + interval '1 day'
         WHERE id LIKE '%0g'";
    world.seed("market.mini_app", newer);
    let rule = |from: &str, facts: Vec<RankingFact>| RankingRule {
        from: Instant::parse(from).unwrap(),
        facts,
    };
    let newest = rule("2026-01-01T00:00:00.000Z", vec![RankingFact::Newest]);
    // Not yet in force by the clock of the module.
    let later = rule("2026-12-02T00:00:00.000Z", vec![RankingFact::Youngest]);
    with(&mut world, |s| s.ranking_rules = vec![newest, later]);
    let answer = list(&world, 1, json!({}), false).await;
    assert_eq!(marks(&answer), ["0g", "0a"]);
    assert_eq!(answer["rankingRule"], "newest:2026-01-01");
    let age = "UPDATE market.version SET age_limit = 12 WHERE mini_app_id LIKE '%0a'";
    world.seed("market.version", age);
    let both = vec![RankingFact::Youngest, RankingFact::Newest];
    let both = rule("2026-02-01T00:00:00.000Z", both);
    with(&mut world, |s| s.ranking_rules = vec![both]);
    let answer = list(&world, 2, json!({}), false).await;
    assert_eq!(marks(&answer), ["0g", "0a"]);
    assert_eq!(answer["rankingRule"], "youngest.newest:2026-02-01");
    let mut bad = settings();
    bad.paid_places_max = 4;
    assert_eq!(bad.check(), Err("market.paidPlacesMax"));
    let twice = vec![RankingFact::Newest, RankingFact::Newest];
    let mut bad = settings();
    bad.ranking_rules = vec![rule("2026-02-01T00:00:00.000Z", twice)];
    assert_eq!(bad.check(), Err("market.rankingRule"));
}

/// Every page to the end; each mini app, and whether it was marked.
async fn walk(world: &World, mut key: u32, between: impl Fn(&World)) -> Vec<(String, bool)> {
    let mut all = Vec::new();
    let mut body = json!({});
    loop {
        let answer = list(world, key, body, false).await;
        for app in answer["miniApps"].as_array().cloned().unwrap_or_default() {
            let id = app["miniAppId"].as_str().unwrap().to_owned();
            all.push((id, app["paid"] == true));
        }
        let Some(next) = answer["nextPageToken"].as_str() else {
            return all;
        };
        body = json!({ "pageToken": next });
        between(world);
        key += 1;
    }
}

/// Live mini apps of the first partner, numbered from 1.
fn many(world: &World, count: u32) {
    let partner = id("ptn", "0a");
    let app = "'mna_01jv000000e0080000' || lpad(n::text, 8, '0')";
    world.seed(
        "market.mini_app",
        &format!(
            "INSERT INTO market.mini_app (id, partner_id, kind, cause_id)
             SELECT {app}, '{partner}', 'web', gen_random_uuid()
             FROM generate_series(1, {count}) AS n"
        ),
    );
    world.seed(
        "market.version",
        &format!(
            "INSERT INTO market.version (mini_app_id, number, revision, state, artifact, scopes,
                capabilities, addresses, age_limit, categories, opening_hours, submitted_by,
                checks, reviewer, second_reviewer, checklist, rollout_share, rollout_steps,
                step_seconds, step_since, cause_id)
             SELECT {app}, 1, 1, 'live', lpad(to_hex(n), 64, '0'), v.scopes, v.capabilities,
                v.addresses, v.age_limit, v.categories, v.opening_hours, v.submitted_by,
                v.checks, v.reviewer, v.second_reviewer, v.checklist, v.rollout_share,
                v.rollout_steps, v.step_seconds, v.step_since, gen_random_uuid()
             FROM generate_series(1, {count}) AS n, market.version AS v
             WHERE v.mini_app_id = '{}' AND v.number = 1",
            id("mna", "0a")
        ),
    );
}

fn once_each(all: &[(String, bool)], count: usize) {
    let mut ids: Vec<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!((all.len(), ids.len()), (count, count));
}

// Verifies: MKT-060.
#[tokio::test(flavor = "multi_thread")]
async fn no_entry_is_shown_twice_or_lost_between_pages() {
    let mut world = World::new().await;
    many(&world, 250);
    // The place of an entry that would stand on the last page.
    let late = "mna_01jv000000e008000000000250";
    let mut body = place("0g", 0);
    body["miniAppId"] = json!(late);
    put(&world, 1, body).await.unwrap();
    let all = walk(&world, 10, |_| {}).await;
    once_each(&all, 252);
    assert_eq!(all[0], (late.to_owned(), true));
    assert_eq!(all.iter().filter(|(_, paid)| *paid).count(), 1);
    // The place ends after the first page, and another begins.
    let change = |world: &World| {
        let end = "UPDATE market.paid_place SET starts_at = now() - interval '2 hours',
             ends_at = now() - interval '1 hour'";
        world.seed("market.paid_place", end);
    };
    once_each(&walk(&world, 20, change).await, 252);
    let newest = RankingRule {
        from: Instant::parse("2026-01-01T00:00:00.000Z").unwrap(),
        facts: vec![RankingFact::Newest],
    };
    with(&mut world, |s| s.ranking_rules = vec![newest]);
    once_each(&walk(&world, 30, |_| {}).await, 252);
    let other = json!({ "pageToken": "~~0~0~mna_01jv000000e00800000000000a" });
    let ask = caller("ListMiniApps", Caller::Customer);
    let done = world.ask(&ask, "ListMiniApps", 40, other).await;
    assert_eq!(code(done), "WLT-0002", "a token of another rule");
}

// Verifies: MKT-060.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    clippy::print_stdout,
    reason = "the test prints how long a page takes"
)]
async fn five_thousand_mini_apps_are_listed_from_an_index() {
    let world = World::new().await;
    many(&world, 5000);
    put(&world, 1, place("0g", 0)).await.unwrap();
    world.one("ANALYZE");
    let begun = std::time::Instant::now();
    let answer = list(&world, 2, json!({}), false).await;
    println!("5,002 mini apps, first page: {:?}", begun.elapsed());
    assert_eq!(marks(&answer).len(), 100);
    let next = answer["nextPageToken"].as_str().unwrap().to_owned();
    let begun = std::time::Instant::now();
    list(&world, 3, json!({ "pageToken": next }), false).await;
    println!("5,002 mini apps, second page: {:?}", begun.elapsed());
    let after = "mna_01jv000000e008000000002500";
    let plan = world.one(&format!(
        "EXPLAIN SELECT * FROM market.listing(NULL, NULL, '', '', 0, 0, '{after}', '{{}}', 1, 100)"
    ));
    println!("{plan}");
    assert!(!plan.contains("Function Scan on listing"), "seen through");
    assert!(plan.contains("mini_app_pkey"), "{plan}");
}
