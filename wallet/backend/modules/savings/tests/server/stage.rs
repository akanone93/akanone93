// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations of the samples, made in a database of their own. The goal of the samples
//! has the ID `..01`, that of somebody else `..99`.

use savings::WalletRole;

use crate::outside::{ME, OTHER, wallet};
use crate::world::World;

/// The UUID of an ID of the samples.
pub(crate) fn uuid(end: &str) -> String {
    let id = kit_ids::SavingsId::parse(&format!("sav_01m8qedc00e0080000000000{end}")).unwrap();
    id.to_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn party_uuid(text: &str) -> String {
    let id = kit_ids::PartyId::parse(text).unwrap();
    id.to_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn wallet_uuid(end: &str) -> String {
    wallet(end)
        .to_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn seed_goal(world: &World, end: &str, owner: &str, pot: &str, lock: &str) {
    let _ = world.db.ask(&format!(
        "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.Seed',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
         INSERT INTO savings.goal (id, owner_party, pot_wallet, name_ref, picture_code,
             currency, target, floor, lock_until, lock_on_target, product_code, terms_version,
             request_key, request_content, created_at)
         VALUES ('{}', '{}', '{}', '{}', 'sample', 'XAF', 5000, 0, {lock}, false, 'sample', 1,
             'seed{end}', '', '2026-12-01T09:15:04.120Z')",
        uuid(end),
        party_uuid(owner),
        wallet_uuid(pot),
        uuid("01"),
    ));
}

pub(crate) async fn stage(given: String) -> World {
    let world = World::new().await;
    let code = given.strip_prefix("refused ").unwrap_or_default();
    {
        let mut state = world.module.outside().state();
        let money = if code == "WLT-2002" { 5000 } else { 0 };
        state.add_wallet(wallet("05"), ME, WalletRole::Pot, money);
        state.add_wallet(wallet("06"), ME, WalletRole::Pot, 0);
        state.add_wallet(wallet("95"), OTHER, WalletRole::Pot, 0);
        if code == "WLT-2000" {
            state.settings.max_goals = 0;
        }
    }
    let locked = code == "WLT-2001" || given == "a locked goal" || given == "an exit asked";
    let lock = if locked { "'2027-07-01'" } else { "NULL" };
    seed_goal(&world, "01", ME, "05", lock);
    seed_goal(&world, "02", ME, "06", lock);
    seed_goal(&world, "99", OTHER, "95", "NULL");
    seed_rule(&world, 1, "01", "01");
    seed_rule(&world, 2, "02", "02");
    seed_rule(&world, 99, "99", "99");
    seed_interest(&world);
    crate::stage_groups::seed(&world, &given);
    crate::stage_insurance::seed(&world, &given);
    if code == "WLT-2006" {
        world.module.outside().state().settings.terms.clear();
    }
    let state = if code == "WLT-2005" { "closed" } else { "open" };
    let ends = if code == "WLT-2003" {
        "2026-12-01"
    } else {
        "2027-03-01"
    };
    let opened = if code == "WLT-2003" {
        "2026-09-01"
    } else {
        "2026-12-01"
    };
    for (end, owner, source) in [("01", ME, "01"), ("02", ME, "02"), ("99", OTHER, "99")] {
        seed_deposit(&world, end, owner, source, (state, opened, ends));
    }
    if given == "an exit asked" {
        ask_exit(&world);
    }
    world.mark(effects(&world));
    world
}

/// One accrued day of the goal and its posting.
fn seed_interest(world: &World) {
    let goal = uuid("01");
    let _ = world.db.ask(&format!(
        "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.Seed',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
         INSERT INTO savings.interest_day (subject_id, business_date, revision, balance,
             decimals, terms_version, tier_code, rate_ppm, accrued)
         VALUES ('{goal}', '2026-12-01', 1, 5000, 0, 1, 'sample', 45000, 60000000000000);
         INSERT INTO savings.interest_posting (id, subject_id, period_key, from_date, to_date,
             gross, tax, net, correction, state, movement_id)
         VALUES ('00000000-0000-4000-8000-000000000001', '{goal}', '2026-12', '2026-12-01',
             '2026-12-01', 60, 3, 57, false, 'done', '{goal}')"
    ));
}

/// A deposit of 5,000 for 90 days.
fn seed_deposit(world: &World, end: &str, owner: &str, source: &str, at: (&str, &str, &str)) {
    let (state, opened, ends) = at;
    let code = if end == "01" { "K7Q2M9X4P1C8" } else { end };
    let _ = world.db.ask(&format!(
        "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.Seed',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
         INSERT INTO savings.deposit (id, owner_party, source_wallet, currency, amount,
             remaining, rate_ppm, early_rate_ppm, tax_ppm, day_count, partial_allowed, minimum,
             terms_version, product_code, term_days, opened_on, matures_on, choice, connected,
             state, request_key, request_content, verification_code, certificate_ref)
         VALUES ('{id}', '{}', '{}', 'XAF', 5000, 5000, 45000, 10000, 50000, 'actual_365',
             false, 1000, 1, 'sample', 90, '{opened}', '{ends}', 'pay_out', false, '{state}',
             'seed-deposit{end}', '', '{code}', '{id}')",
        party_uuid(owner),
        wallet_uuid(source),
        id = uuid(end),
    ));
}

/// A paused plan of the goal, approved earlier.
fn seed_rule(world: &World, number: u32, goal: &str, source: &str) {
    let id = format!("00000000-0000-4000-8000-{number:012}");
    let actor = if goal == "99" { OTHER } else { ME };
    let _ = world.db.ask(&format!(
        "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.Seed',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
         INSERT INTO savings.mandate (id, rule_id, request_key, request_content, state)
         VALUES ('{id}', '{id}', 'seed{number}', '', 'live');
         INSERT INTO savings.rule (id, goal_id, actor, source_wallet, kind, period, day, amount,
             max_per_run, max_per_month, approval_id, mandate_id, state, start_date)
         VALUES ('{id}', '{}', '{}', '{}', 'fixed_plan', 'monthly', 1, 5000, 5000, 9000,
             '{}', '{id}', 'paused', '2026-12-01')",
        uuid(goal),
        party_uuid(actor),
        wallet_uuid(source),
        uuid("01"),
    ));
}

/// What a second effect of a repeat would add to.
pub(crate) fn effects(world: &World) -> usize {
    let rows = world.db.ask(
        "SELECT (SELECT count(*) FROM savings.request) + (SELECT count(*) FROM savings.goal)
             + (SELECT count(*) FROM savings.kit_outbox)
             + (SELECT count(*) FROM savings.group_line) + (SELECT count(*) FROM savings.policy)
             + (SELECT count(*) FROM savings.claim)",
    );
    let outside = world.module.outside().state();
    rows.parse::<usize>().unwrap() + outside.pots.len() + outside.moved.len()
}

fn ask_exit(world: &World) {
    let _ = world.db.ask(
        "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.Seed',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
         UPDATE savings.goal SET exit_requested_at = transaction_timestamp(),
             exit_allowed_at = transaction_timestamp() + interval '24 hours'
         WHERE request_key IN ('seed01', 'seed02')",
    );
}
