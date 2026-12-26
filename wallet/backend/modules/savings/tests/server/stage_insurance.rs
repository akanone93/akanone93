// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The policies and claims of the samples.

use jiff::civil::date;
use savings::{Cancellation, ClaimReport, CoverState};

use crate::outside::{ME, OTHER, party, wallet};
use crate::stage::uuid;
use crate::world::World;

pub(crate) const CLAIM: &str = "00000000-0000-4000-8000-000000000001";

fn hex(bytes: [u8; 16]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn seed_sql(world: &World, sql: &str) {
    let _ = world.db.ask(&format!(
        "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.Seed',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
         {sql}"
    ));
}

fn seed_quote(world: &World, id: &str, quote_ref: &str, owner: &str, expires: &str) {
    seed_sql(
        world,
        &format!(
            "INSERT INTO savings.quote (id, quote_ref, holder_party, insured_party,
             insurer_code, product_code, insurer_quote_ref, currency, premium, cover, frequency,
             cover_from, cover_to, disclosure_version, renews, expires_at)
         VALUES ('{id}', '{quote_ref}', '{owner}', '{owner}', 'sample', 'sample', 'theirs',
             'XAF', 5000, 100000, 'daily', '2026-12-01', '2027-03-01', 1, true, '{expires}')",
            owner = hex(party(owner).to_bytes()),
        ),
    );
}

/// A policy with renewal agreed, in the given state.
pub(crate) fn seed_policy(world: &World, end: &str, owner: &str, state: &str) {
    let quote = format!("00000000-0000-4000-8000-0000000000{end}");
    seed_quote(
        world,
        &quote,
        &format!("seeded{end}"),
        owner,
        "2026-12-01T10:00:00.000Z",
    );
    let source = if owner == ME { "01" } else { "99" };
    seed_sql(
        world,
        &format!(
            "INSERT INTO savings.policy (id, holder_party, insured_party, insurer_code,
             product_code, quote_id, insurer_quote_ref, currency, premium, frequency,
             cover_from, cover_to, disclosure_version, renews, source_wallet, auto_renew,
             mandate_id, mandate_state, next_premium_on, state, request_key, request_content)
         VALUES ('{}', '{owner}', '{owner}', 'sample', 'sample', '{quote}', 'theirs', 'XAF',
             5000, 'daily', '2026-12-01', '2027-03-01', 1, true, '{}', true, '{quote}', 'live',
             '2027-01-01', '{state}', 'seed-policy{end}', '')",
            uuid(end),
            hex(wallet(source).to_bytes()),
            owner = hex(party(owner).to_bytes()),
        ),
    );
}

fn seed_claim(world: &World, claim: &str, policy: &str, state: &str) {
    seed_sql(
        world,
        &format!(
            "INSERT INTO savings.claim (id, policy_id, event_date, answers_ref, photo_refs,
             state, request_key, request_content)
         VALUES ('{claim}', '{}', '2026-12-01', '{}', '{CLAIM}', '{state}',
             'seed-{claim}', '')",
            uuid(policy),
            hex(
                kit_ids::PrivateTextId::parse("nte_01m8qedc00e008000000000001")
                    .unwrap()
                    .to_bytes()
            ),
        ),
    );
}

pub(crate) fn seed(world: &World, given: &str) {
    let expired = given == "refused WLT-2020";
    let ends = if expired {
        "2026-12-01T09:00:00.000Z"
    } else {
        "2026-12-01T10:00:00.000Z"
    };
    seed_quote(
        world,
        "00000000-0000-4000-8000-000000000050",
        "K7Q2M9X4P1C8",
        ME,
        ends,
    );
    let active = matches!(
        given,
        "an active policy" | "an insurer asking" | "refused WLT-2021"
    );
    seed_policy(world, "01", ME, if active { "active" } else { "buying" });
    if given == "a second policy" || given == "an active policy" {
        seed_policy(world, "02", ME, if active { "active" } else { "buying" });
        let id = "sav_01m8qedc00e008000000000002".to_owned();
        let mut outside = world.module.outside().state();
        let cover = outside.insurer.cover(CoverState::Active, date(2027, 1, 1));
        outside.insurer.covers.insert(id, cover);
    }
    seed_policy(world, "99", OTHER, "buying");
    let asking = given == "an insurer asking";
    let state = if asking {
        "information_needed"
    } else {
        "sending"
    };
    seed_claim(world, CLAIM, "01", state);
    seed_claim(
        world,
        "00000000-0000-4000-8000-000000000099",
        "99",
        "sending",
    );
    let mut outside = world.module.outside().state();
    let insurer = &mut outside.insurer;
    if active {
        let cover = insurer.cover(CoverState::Active, date(2027, 1, 1));
        let id = "sav_01m8qedc00e008000000000001".to_owned();
        insurer.covers.insert(id, cover);
    }
    if asking {
        insurer.decide(CLAIM, ClaimReport::InformationNeeded, None);
    }
    if given == "a checking insurer" {
        insurer.buys_as = CoverState::Checking;
    }
    if given == "refused WLT-2021" {
        insurer.cancel_as = Cancellation::Refused;
    }
}
