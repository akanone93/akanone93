// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations of the samples of groups. Group `..01` is that of the signed-in person,
//! group `..99` that of somebody else.

use core::fmt::Write as _;

use savings::WalletRole;

use crate::outside::{ME, OTHER, wallet};
use crate::world::World;

pub(crate) const B: &str = "pty_01jv000000e00800000000000b";
pub(crate) const C: &str = "pty_01jv000000e00800000000000c";
pub(crate) const D: &str = "pty_01jv000000e00800000000000d";

fn hex(bytes: [u8; 16]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

pub(crate) fn group_uuid(end: &str) -> String {
    let id = format!("grp_01m8qedc00e0080000000000{end}");
    hex(kit_ids::SavingsGroupId::parse(&id).unwrap().to_bytes())
}

pub(crate) fn party_hex(text: &str) -> String {
    hex(kit_ids::PartyId::parse(text).unwrap().to_bytes())
}

pub(crate) fn name_hex() -> String {
    let id = kit_ids::PrivateTextId::parse("nte_01m8qedc00e008000000000001").unwrap();
    hex(id.to_bytes())
}

/// Runs statements as the owner of the database, under a cause.
pub(crate) fn by_hand(world: &World, statements: &str) -> String {
    world.db.ask(&format!(
        "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.Seed',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
         {statements}"
    ))
}

/// The rules of the samples.
pub(crate) fn rules() -> String {
    r#"{"contribution":{"currencyCode":"XAF","minorUnits":"5000"},
        "period":"SAVINGS_RULE_PERIOD_DAILY","startDate":"2027-03-01",
        "order":"SAVINGS_PAYOUT_ORDER_FIXED","graceDays":1,
        "lateFee":{"currencyCode":"XAF","minorUnits":"500"},"payoutApprovals":1,
        "votesNeeded":1,"leavingShare":{"value":1000000},"solidarityCover":true,
        "deathPaysHeirs":true}"#
        .to_owned()
}

/// A group with its members: party, role and state.
pub(crate) fn seed_group(world: &World, end: &str, kind: &str, state: &str, currency: &str) {
    let id = group_uuid(end);
    let started = if state == "forming" {
        "NULL"
    } else {
        "'2026-12-01T00:00:00Z'"
    };
    by_hand(
        world,
        &format!(
            "INSERT INTO savings.\"group\" (id, kind, wallet_id, name_ref, currency,
                 rules_version, rules, state, request_key, request_content, started_at)
             VALUES ('{id}', '{kind}', '{}', '{}', '{currency}', 1, '{}', '{state}',
                 'seed{end}', '', {started})",
            hex(wallet(&format!("8{}", &end[1..])).to_bytes()),
            name_hex(),
            rules(),
        ),
    );
}

pub(crate) fn seed_member(world: &World, end: &str, party: &str, role: &str, state: &str) {
    by_hand(
        world,
        &format!(
            "INSERT INTO savings.member (group_id, party_id, role, state, position,
                 role_since, invited_at)
             VALUES ('{}', '{}', '{role}', '{state}',
                 (SELECT count(*) + 1 FROM savings.member WHERE group_id = '{0}'),
                 '2026-12-01T00:00:00Z', '2026-12-25T00:00:00Z')",
            group_uuid(end),
            party_hex(party),
        ),
    );
}

/// A contribution of each of these, already booked in the group wallet.
pub(crate) fn seed_paid(world: &World, end: &str, paid: &[(&str, i64)]) {
    for (number, (party, amount)) in paid.iter().enumerate() {
        by_hand(
            world,
            &format!(
                "INSERT INTO savings.group_entry (movement_id, group_id, party_id, amount,
                     incoming, booked_at)
                 VALUES ('01900000-0000-7000-8000-{:012}', '{}', '{}', {amount}, true,
                     '2026-12-02T00:00:00Z')",
                number + 1,
                group_uuid(end),
                party_hex(party),
            ),
        );
        let pot = wallet(&format!("8{}", &end[1..]));
        world.module.outside().state().add_money(pot, *amount);
    }
}

fn seed_request(world: &World, number: &str, end: &str, receiver: &str) {
    by_hand(
        world,
        &format!(
            "SELECT savings.add_request('00000000-0000-4000-8000-0000000000{number}', '{}',
                 'aid', '{}', 5000, NULL, NULL, 72, 'seed-request{number}')",
            group_uuid(end),
            party_hex(receiver),
        ),
    );
}

fn seed_vote(world: &World, number: &str, end: &str) {
    by_hand(
        world,
        &format!(
            "INSERT INTO savings.vote (id, group_id, subject, needed, request_key)
             VALUES ('00000000-0000-4000-8000-0000000000{number}', '{}', 'close', 3,
                 'seed-vote{number}')",
            group_uuid(end),
        ),
    );
}

/// The groups of one situation.
pub(crate) fn seed(world: &World, given: &str) {
    let code = given.strip_prefix("refused ").unwrap_or_default();
    let active = matches!(
        given,
        "an active group" | "a payout asked" | "a vote open" | "a death"
    ) || matches!(
        code,
        "WLT-2012" | "WLT-2013" | "WLT-2014" | "WLT-2015" | "WLT-2016"
    );
    {
        let mut state = world.module.outside().state();
        state.add_wallet(wallet("81"), ME, WalletRole::Other, 0);
        state.add_wallet(wallet("89"), OTHER, WalletRole::Other, 0);
        state.add_wallet(wallet("82"), ME, WalletRole::Other, 0);
        for (end, owner) in [("b1", B), ("c1", C)] {
            state.add_wallet(wallet(end), owner, WalletRole::Own, 100_000);
        }
        if code == "WLT-2015" {
            state.settings.groups.balance_max = 0;
        }
    }
    let currency = if code == "WLT-2010" { "ETB" } else { "XAF" };
    let state = if active { "active" } else { "forming" };
    seed_group(world, "01", "mutual_aid", state, currency);
    let member = if active { "active" } else { "invited" };
    if code == "WLT-2011" || given == "joining" {
        seed_member(world, "01", B, "chair", "invited");
        seed_member(world, "01", ME, "member", "invited");
    } else {
        seed_member(world, "01", ME, "chair", member);
        let committed = if given == "the approval is demanded" {
            "accepted"
        } else {
            member
        };
        seed_member(world, "01", B, "treasurer", committed);
    }
    if active {
        seed_member(world, "01", C, "member", "active");
        seed_member(world, "01", D, "member", "active");
        if code != "WLT-2014" {
            seed_paid(world, "01", &[(ME, 5000), (B, 5000), (C, 5000), (D, 5000)]);
        }
    }
    if !active {
        // The group of a second request: the same people in the same places.
        let mine = if code == "WLT-2011" || given == "joining" {
            "member"
        } else {
            "chair"
        };
        let other = if mine == "member" {
            "chair"
        } else {
            "treasurer"
        };
        seed_group(world, "02", "mutual_aid", "forming", currency);
        seed_member(world, "02", B, other, "invited");
        seed_member(world, "02", ME, mine, "invited");
    }
    seed_group(world, "99", "mutual_aid", "active", "XAF");
    seed_member(world, "99", OTHER, "chair", "active");
    seed_request(world, "99", "99", OTHER);
    seed_vote(world, "99", "99");
    if given == "a payout asked" || matches!(code, "WLT-2012" | "WLT-2016") {
        seed_request(world, "01", "01", C);
    }
    if given == "a vote open" {
        seed_vote(world, "01", "01");
    }
    if code == "WLT-2016" {
        by_hand(world, "UPDATE savings.\"group\" SET frozen = true");
    }
    if given == "a death" {
        by_hand(
            world,
            &format!(
                "UPDATE savings.member SET state = 'deceased', held = 5000
                 WHERE party_id = '{}'",
                party_hex(C)
            ),
        );
    }
}
