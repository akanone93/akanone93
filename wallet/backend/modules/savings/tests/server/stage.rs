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
    if given == "an exit asked" {
        ask_exit(&world);
    }
    world.mark(effects(&world));
    world
}

/// What a second effect of a repeat would add to.
pub(crate) fn effects(world: &World) -> usize {
    let rows = world.db.ask(
        "SELECT (SELECT count(*) FROM savings.request) + (SELECT count(*) FROM savings.goal)
             + (SELECT count(*) FROM savings.kit_outbox)",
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
