// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Groups under attack: who may take money out, and how much.

use savings::GroupContribution;
use serde_json::{Value, json};

use crate::outside::{ME, party, wallet, xaf};
use crate::stage_groups::{B, C, D, by_hand, group_uuid, party_hex, seed};
use crate::world::{World, money};

const GROUP: &str = "grp_01m8qedc00e008000000000001";
const REQUEST: &str = "00000000-0000-4000-8000-000000000001";

async fn world(given: &str) -> World {
    let world = World::new().await;
    seed(&world, given);
    world
}

fn ask(receiver: &str, amount: i64) -> Value {
    json!({"groupId": GROUP, "kind": "SAVINGS_REQUEST_KIND_AID", "receiverPartyId": receiver,
        "amount": money(amount)})
}

/// Who has the pass of the sample decides; the others are written as the database takes it.
fn decide_by(world: &World, request: &str, who: &str, number: u32) -> String {
    by_hand(
        world,
        &format!(
            "SELECT savings.decide('{request}', '{}', true, 'apr{number}', 'same', 7)",
            party_hex(who)
        ),
    )
}

fn claim(world: &World, request: &str, barred: &str) -> String {
    by_hand(
        world,
        &format!("SELECT savings.claim_request('{request}', 7, ARRAY[{barred}]::uuid[])"),
    )
}

fn state(world: &World, request: &str) -> String {
    world.db.ask(&format!(
        "SELECT state FROM savings.group_request WHERE id = '{request}'"
    ))
}

// Verifies: SAV-045.
// Example: SAV-045/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_receiver_does_not_count_and_a_further_member_stands_in() {
    let world = world("an active group").await;
    let made = world
        .approved("RequestGroupPayout", 1, ask(ME, 5000))
        .await
        .unwrap();
    let id = made["request"]["id"].as_str().unwrap().to_owned();
    assert_eq!(made["request"]["approvalsNeeded"], 3);
    // The chair is the receiver: their own approval is refused.
    let own = world
        .approved(
            "DecideGroupRequest",
            2,
            json!({"requestId": id, "approve": true}),
        )
        .await;
    assert_eq!(own, Err("WLT-2011".to_owned()));
    decide_by(&world, &id, B, 1);
    decide_by(&world, &id, C, 2);
    assert_eq!(claim(&world, &id, "").lines().last(), Some("WAIT"));
    decide_by(&world, &id, D, 3);
    // One of the three is restricted by now: no money moves.
    let barred = format!("'{}'", party_hex(D));
    assert_eq!(claim(&world, &id, &barred).lines().last(), Some("WAIT"));
    assert_eq!(claim(&world, &id, "").lines().last(), Some("OK"));
}

// Verifies: SAV-045, SAV-055.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_treasurer_and_an_approval_of_another_request_do_not_pay() {
    let world = world("an active group").await;
    by_hand(
        &world,
        &format!(
            "UPDATE savings.member SET role_since = transaction_timestamp()
             WHERE party_id = '{}' AND group_id = '{}'",
            party_hex(B),
            group_uuid("01")
        ),
    );
    let made = world
        .approved("RequestGroupPayout", 1, ask(C, 5000))
        .await
        .unwrap();
    let id = made["request"]["id"].as_str().unwrap().to_owned();
    assert!(decide_by(&world, &id, B, 1).ends_with("NOT_ALLOWED"));
    let second = world
        .approved("RequestGroupPayout", 2, ask(D, 5000))
        .await
        .unwrap();
    let other = second["request"]["id"].as_str().unwrap().to_owned();
    assert!(decide_by(&world, &id, D, 2).ends_with("OK"));
    // The same approval once more, for another request: it is not counted there.
    let reused = world.db.ask(&format!(
        "SELECT count(*) FROM savings.decision WHERE request_id = '{other}'"
    ));
    decide_by(&world, &other, C, 2);
    let after = world.db.ask(&format!(
        "SELECT count(*) FROM savings.decision WHERE request_id = '{other}'"
    ));
    assert_eq!((reused.as_str(), after.as_str()), ("0", "0"));
}

// Verifies: SAV-046.
// Example: SAV-046/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_requests_never_take_more_than_the_group_holds() {
    let world = world("an active group").await;
    let mut ids = Vec::new();
    for (key, receiver) in [(1, C), (2, D)] {
        let made = world
            .approved("RequestGroupPayout", key, ask(receiver, 14_000))
            .await
            .unwrap();
        ids.push(made["request"]["id"].as_str().unwrap().to_owned());
    }
    for (number, id) in (1..).zip(&ids) {
        let third = if number == 1 { D } else { C };
        for (step, who) in [ME, B, third].iter().enumerate() {
            decide_by(&world, id, who, number * 10 + u32::try_from(step).unwrap());
        }
    }
    assert_eq!(claim(&world, &ids[0], "").lines().last(), Some("OK"));
    assert_eq!(claim(&world, &ids[1], "").lines().last(), Some("FUNDS"));
    assert_eq!(state(&world, &ids[0]), "executing");
    assert_eq!(state(&world, &ids[1]), "failed");
}

// Verifies: SAV-045, SAV-046.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_refuses_what_the_module_may_not_write() {
    let world = world("a payout asked").await;
    for statement in [
        "UPDATE savings.group_request SET state = 'executing'",
        "INSERT INTO savings.group_entry SELECT * FROM savings.group_entry",
        "UPDATE savings.member SET held = 0",
    ] {
        let may = world.db.ask(&format!(
            "SELECT has_table_privilege('savings_write', '{}', '{}')",
            statement
                .split_whitespace()
                .find(|w| w.starts_with("savings."))
                .unwrap(),
            statement.split_whitespace().next().unwrap()
        ));
        assert_eq!(may, "f", "{statement}");
    }
    // Not even the owner changes receiver or amount of a request that was approved.
    let changed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        by_hand(
            &world,
            "UPDATE savings.group_request SET amount = amount + 1",
        )
    }));
    assert!(changed.is_err());
    assert_eq!(state(&world, REQUEST), "approving");
}

// Verifies: SAV-052.
// Example: SAV-052/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_share_of_a_dead_member_waits_for_staff() {
    let world = world("an active group").await;
    let mut context = world.context();
    world
        .module
        .member_deceased(&mut context, party(C))
        .await
        .unwrap();
    let claimed = world.approved("RequestGroupPayout", 1, ask(C, 5000)).await;
    assert_eq!(claimed, Err("WLT-2011".to_owned()));
    // What is kept for the heirs is not free for anybody else.
    let more = world
        .approved("RequestGroupPayout", 2, ask(D, 15_001))
        .await;
    assert_eq!(more, Err("WLT-2014".to_owned()));
}

/// The parts of a share-out, calculated a second time.
fn shares(total: i64, weights: &[(&str, i64)]) -> Vec<(String, i64)> {
    let sum: i64 = weights.iter().map(|w| w.1).sum();
    let mut parts: Vec<(i64, String, i64)> = weights
        .iter()
        .map(|(who, weight)| {
            let product = i128::from(total) * i128::from(*weight);
            let part = i64::try_from(product / i128::from(sum)).unwrap();
            let rest = i64::try_from(product % i128::from(sum)).unwrap();
            (rest, party_hex(who), part)
        })
        .collect();
    parts.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let left = total - parts.iter().map(|p| p.2).sum::<i64>();
    let mut out: Vec<(String, i64)> = parts
        .into_iter()
        .enumerate()
        .map(|(place, p)| (p.1, p.2 + i64::from(i64::try_from(place).unwrap() < left)))
        .collect();
    out.sort();
    out
}

// Verifies: SAV-053.
#[tokio::test(flavor = "multi_thread")]
async fn a_share_out_adds_up_to_the_last_unit_and_closes_at_zero() {
    let world = world("an active group").await;
    let mut context = world.context();
    let extra = GroupContribution {
        group: kit_ids::SavingsGroupId::parse(GROUP).unwrap(),
        member: party(ME),
        movement: kit_ids::MovementId::parse("mov_01m8qedc00e008000000000009").unwrap(),
        amount: xaf(1),
    };
    for _ in 0..2 {
        world
            .module
            .group_contribution_completed(&mut context, extra)
            .await
            .unwrap();
    }
    world.module.outside().state().add_money(wallet("81"), 1);
    by_hand(
        &world,
        &format!("SELECT savings.begin_closing('{}', 72)", group_uuid("01")),
    );
    let id = world
        .db
        .ask("SELECT id FROM savings.group_request WHERE kind = 'share_out'");
    for (number, who) in [ME, B, C].iter().enumerate() {
        decide_by(&world, &id, who, u32::try_from(number).unwrap() + 1);
    }
    assert_eq!(claim(&world, &id, "").lines().last(), Some("OK"));
    let lines = world.db.ask(&format!(
        "SELECT string_agg(replace(party_id::text, '-', '') || ':' || amount, ',' ORDER BY party_id)
         FROM savings.group_line WHERE request_id = '{id}'"
    ));
    let wanted = shares(20_001, &[(ME, 5001), (B, 5000), (C, 5000), (D, 5000)]);
    let wanted: Vec<String> = wanted.iter().map(|(p, a)| format!("{p}:{a}")).collect();
    assert_eq!(lines, wanted.join(","));
}

// Verifies: SAV-044, SAV-057.
#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_learns_nothing_and_a_restricted_person_does_nothing() {
    let world = world("an active group").await;
    let by_id = json!({"groupId": GROUP});
    let strange = json!({"groupId": "grp_01m8qedc00e008000000000099"});
    let read = world.me("GetGroup", 1, strange).await;
    assert_eq!(read, Err("WLT-0004".to_owned()));
    world.module.outside().state().barred.insert(ME.to_owned());
    let asked = world.approved("RequestGroupPayout", 2, ask(C, 1)).await;
    assert_eq!(asked, Err("WLT-2011".to_owned()));
    let voted = world
        .me(
            "OpenVote",
            3,
            json!({"groupId": GROUP, "subject": "SAVINGS_VOTE_SUBJECT_CLOSE"}),
        )
        .await;
    assert_eq!(voted, Err("WLT-2011".to_owned()));
    world.me("GetGroup", 4, by_id).await.unwrap();
}
