// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The flows of a group: rotation with a late member, leaving, expelling, death, share-out,
//! the drawn order, and a payout that stops at any step on two programs.

use std::sync::Arc;

use kit_contract::testing::Ask;
use savings::GroupContribution;
use serde_json::{Value, json};

use crate::outside::{ME, party, wallet, xaf};
use crate::stage_groups::{B, C, D, by_hand, group_uuid, party_hex, seed, seed_member};
use crate::world::{World, operation};

const GROUP: &str = "grp_01m8qedc00e008000000000001";

fn group() -> kit_ids::SavingsGroupId {
    kit_ids::SavingsGroupId::parse(GROUP).unwrap()
}

/// The last line of an answer of statements run by hand.
fn last(world: &World, statement: &str) -> String {
    let answer = by_hand(world, statement);
    answer.lines().last().unwrap_or_default().to_owned()
}

async fn run(world: &World) {
    let mut context = world.context();
    world.module.run_groups(&mut context).await.unwrap();
}

/// The newest open request of the group.
fn open_request(world: &World) -> String {
    world.db.ask(&format!(
        "SELECT id FROM savings.group_request WHERE group_id = '{}' AND state = 'approving'",
        group_uuid("01")
    ))
}

/// These members approve, and the request is taken to execution.
fn approve_and_claim(world: &World, request: &str, who: &[&str]) {
    for (number, member) in who.iter().enumerate() {
        let done = last(
            world,
            &format!(
                "SELECT savings.decide('{request}', '{}', true, '{request}{number}', 's', 7)",
                party_hex(member)
            ),
        );
        assert_eq!(done, "OK", "{member}");
    }
    let claim = format!("SELECT savings.claim_request('{request}', 7, '{{}}')");
    assert_eq!(last(world, &claim), "OK");
}

fn state_of(world: &World, member: &str) -> String {
    world.db.ask(&format!(
        "SELECT state FROM savings.member WHERE party_id = '{}' AND group_id = '{}'",
        party_hex(member),
        group_uuid("01")
    ))
}

async fn contribute(world: &World, member: &str, number: u32) {
    let done = GroupContribution {
        group: group(),
        member: party(member),
        movement: kit_ids::MovementId::parse(&format!("mov_01m8qedc00e0080000000000{number}"))
            .unwrap(),
        amount: xaf(5000),
    };
    let mut context = world.context();
    world
        .module
        .group_contribution_completed(&mut context, done)
        .await
        .unwrap();
    world.module.outside().state().add_money(wallet("81"), 5000);
}

/// A rotating group whose first period is due today, paid by all but the last member; the
/// grace time then passes.
async fn rotation() -> World {
    let world = World::new().await;
    seed(&world, "refused WLT-2014");
    let today = world.module.outside().state().today;
    // The seeded group, without money, becomes a rotating one.
    by_hand(
        &world,
        &format!(
            "ALTER TABLE savings.\"group\" DISABLE TRIGGER group_guard;
             UPDATE savings.\"group\" SET kind = 'rotating',
                 rules = jsonb_set(rules, '{{startDate}}', to_jsonb('{today}'::text))
             WHERE id = '{}';
             ALTER TABLE savings.\"group\" ENABLE TRIGGER group_guard",
            group_uuid("01")
        ),
    );
    run(&world).await;
    for (number, member) in (11..).zip([ME, B, C]) {
        contribute(&world, member, number).await;
    }
    let later = today.checked_add(jiff::Span::new().days(2)).unwrap();
    world.module.outside().state().today = later;
    run(&world).await;
    world
}

// Verifies: SAV-048, SAV-049.
// Example: SAV-049/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_member_pays_a_fee_and_the_rotation_goes_to_its_turn() {
    let world = rotation().await;
    let late = world.db.ask(&format!(
        "SELECT state || ' ' || late_fee FROM savings.group_due
         WHERE party_id = '{}' AND period = 0",
        party_hex(D)
    ));
    assert_eq!(late, "covered 500");
    let request = open_request(&world);
    let asked = world.db.ask(&format!(
        "SELECT replace(receiver_party_id::text, '-', '') || ' ' || amount
         FROM savings.group_request WHERE id = '{request}'"
    ));
    assert_eq!(asked, format!("{} 15000", party_hex(ME)));
}

// Verifies: SAV-046.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "a stop is a task that ends by itself"
)]
async fn a_payout_that_stops_at_any_step_pays_once_on_two_programs() {
    for step in 1.. {
        let world = Arc::new(rotation().await);
        let request = open_request(&world);
        approve_and_claim(&world, &request, &[B, C, D]);
        let before = world.module.outside().state().balance(wallet("01"));
        world
            .stop
            .0
            .store(step, core::sync::atomic::Ordering::SeqCst);
        let program = world.clone();
        let stopped = tokio::spawn(async move { run(&program).await })
            .await
            .is_err();
        world.stop.0.store(0, core::sync::atomic::Ordering::SeqCst);
        tokio::join!(run(&world), run(&world));
        let after = world.module.outside().state().balance(wallet("01"));
        assert_eq!(after - before, 15_000, "step {step}");
        let ended = world.db.ask(&format!(
            "SELECT r.state || ' ' || (SELECT count(*) FROM savings.group_entry AS e
                 WHERE NOT e.incoming)
             FROM savings.group_request AS r WHERE r.id = '{request}'"
        ));
        assert_eq!(ended, "paid 1", "step {step}");
        if !stopped {
            assert!(step > 3, "too few boundaries: {step}");
            break;
        }
    }
}

// Verifies: SAV-050, SAV-051, SAV-052, SAV-053.
#[tokio::test(flavor = "multi_thread")]
async fn leaving_expelling_death_and_closing_leave_nothing_behind() {
    let world = World::new().await;
    seed(&world, "an active group");
    let own = world.module.outside().state().balance(wallet("01"));
    let leave = json!({"groupId": GROUP});
    world
        .approved("LeaveGroup", 1, leave.clone())
        .await
        .unwrap();
    // A refused refund is asked for again.
    let first = open_request(&world);
    let refuse = format!(
        "SELECT savings.decide('{first}', '{}', false, 'no', 's', 7)",
        party_hex(B)
    );
    assert_eq!(last(&world, &refuse), "OK");
    run(&world).await;
    let refund = open_request(&world);
    assert_ne!(refund, first);
    approve_and_claim(&world, &refund, &[B, C, D]);
    run(&world).await;
    assert_eq!(state_of(&world, ME), "left");
    let read = world.me("GetGroup", 3, leave).await;
    assert_eq!(read, Err("WLT-0004".to_owned()));
    assert_eq!(
        world.module.outside().state().balance(wallet("01")),
        own + 5000
    );

    // B and C expel D, whose share is asked for as for leaving.
    let vote = "00000000-0000-4000-8000-000000000050";
    let opened = last(
        &world,
        &format!(
            "SELECT savings.open_vote('{vote}', '{}', '{}', 'expulsion', '{}', NULL, 'k', 'x')",
            group_uuid("01"),
            party_hex(B),
            party_hex(D)
        ),
    );
    assert_eq!(opened, "OK");
    let cast = |who: &str, number: u32| {
        format!(
            "SELECT savings.cast_vote('{vote}', '{}', true, 'v{number}')",
            party_hex(who)
        )
    };
    assert_eq!(last(&world, &cast(D, 1)), "NOT_ALLOWED");
    assert_eq!(last(&world, &cast(B, 2)), "OK");
    assert_eq!(last(&world, &cast(B, 3)), "STATE");
    assert_eq!(last(&world, &cast(C, 4)), "OK");
    let follow = format!("SELECT savings.follow_vote('{vote}', 72)");
    assert_eq!(last(&world, &follow), "OK");
    assert_eq!(state_of(&world, D), "expelled");
    let refund = open_request(&world);
    approve_and_claim(&world, &refund, &[B, C]);
    run(&world).await;

    let mut context = world.context();
    world
        .module
        .member_deceased(&mut context, party(C))
        .await
        .unwrap();
    let staff = operation("ReleaseDeceasedShare");
    let release = json!({"groupId": GROUP, "deceasedPartyId": C, "receiverPartyId": B,
        "reasonCode": "sample"});
    let ask = Ask::by(staff, staff.access.first().unwrap());
    let done: Value = world
        .send(ask, "ReleaseDeceasedShare", 2, release)
        .await
        .unwrap();
    assert_eq!(done["request"]["state"], "SAVINGS_REQUEST_STATE_PAID");

    by_hand(
        &world,
        &format!("SELECT savings.begin_closing('{}', 72)", group_uuid("01")),
    );
    let share = open_request(&world);
    approve_and_claim(&world, &share, &[B]);
    run(&world).await;
    run(&world).await;
    assert_eq!(world.module.outside().state().balance(wallet("81")), 0);
    let ended = world.db.ask(&format!(
        "SELECT state || ' ' || savings.free_funds(id) FROM savings.\"group\" WHERE id = '{}'",
        group_uuid("01")
    ));
    assert_eq!(ended, "closed 0");
}

// Verifies: SAV-040, SAV-041, SAV-043.
// Example: SAV-041/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_discards_acceptances_and_the_order_follows_the_numbers() {
    let world = World::new().await;
    seed(&world, "");
    seed_member(&world, "01", C, "member", "accepted");
    let id = group_uuid("01");
    let secret = "07".repeat(32);
    let rules = crate::stage_groups::rules().replace("_FIXED", "_DRAWN");
    let propose = format!(
        "SELECT savings.propose_rules('{id}', '{}', '{rules}', decode('{secret}', 'hex'),
             '2026-12-01')",
        party_hex(ME)
    );
    assert_eq!(last(&world, &propose), "OK");
    assert_eq!(state_of(&world, C), "invited");
    let accept = |who: &str, version: u32, number: &str| {
        format!(
            "SELECT savings.accept('{id}', '{}', {version}, decode('{}', 'hex'))",
            party_hex(who),
            number.repeat(32)
        )
    };
    assert_eq!(last(&world, &accept(ME, 1, "01")), "STATE");
    for (who, number) in [(ME, "01"), (B, "02"), (C, "03")] {
        assert_eq!(last(&world, &accept(who, 2, number)), "OK");
    }
    // The second calculation of the order.
    let numbers = format!("{}{}{}", "01".repeat(32), "02".repeat(32), "03".repeat(32));
    let wanted = world.db.ask(&format!(
        "SELECT string_agg(p::text, ',' ORDER BY savings.hmac256(decode('{secret}', 'hex'),
             uuid_send(p) || decode('{numbers}', 'hex')))
         FROM unnest(ARRAY['{}', '{}', '{}']::uuid[]) AS p",
        party_hex(ME),
        party_hex(B),
        party_hex(C)
    ));
    let drawn = world.db.ask(&format!(
        "SELECT string_agg(party_id::text, ',' ORDER BY position) FROM savings.member
         WHERE group_id = '{id}'"
    ));
    assert_eq!(drawn, wanted);
    // RFC 4231, test case 2.
    let mac = world.db.ask(
        "SELECT encode(savings.hmac256(convert_to('Jefe', 'UTF8'),
             convert_to('what do ya want for nothing?', 'UTF8')), 'hex')",
    );
    assert_eq!(
        mac,
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
}
