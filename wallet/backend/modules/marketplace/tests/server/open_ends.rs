// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Refunds that come late or are themselves refunded, more offers than one movement is weighed
//! against, and the calls that no partner can repeat any more.

use marketplace::Linked;

use crate::offers::{cashback, completed, movement, xaf};
use crate::world::{World, id};

fn held(world: &World) -> String {
    world.one("SELECT state || ' ' || value || ' ' || owed_back FROM market.benefit")
}

// Verifies: MKT-074. A refund that arrives while the cashback is on its way.
#[tokio::test(flavor = "multi_thread")]
async fn a_refund_while_the_cashback_is_being_paid_is_noted_and_told_to_staff() {
    for (done, after, alerts) in [
        (true, "paid 10 5", vec!["benefit_to_take_back"]),
        (false, "cancelled 10 0", vec!["benefit_refused"; 0]),
    ] {
        let world = World::new().await;
        world.offer(1, "offer.late", cashback(10)).await;
        world.completes(&completed(1, 1_000)).await;
        world.hold_passes();
        world.pays().await;
        world.gives_back(1, 2, 500).await;
        assert_eq!(held(&world), "paying 10 5", "noted at once");
        // The same movement is asked again with the same amount.
        world.pays().await;
        let asked = world.others.said().rewards.clone();
        assert!(asked.iter().all(|a| *a == asked[0]) && asked[0].money == Some(xaf(10)));
        world.finished(asked[0].movement, done).await;
        world.finished(asked[0].movement, done).await;
        assert_eq!(held(&world), after);
        assert_eq!(world.others.alerts(), alerts);
    }
}

// Verifies: MKT-074. A refund of a refund counts, along the whole chain, never beyond the
// payment.
#[tokio::test(flavor = "multi_thread")]
async fn a_refund_of_a_refund_is_followed_along_the_chain() {
    let world = World::new().await;
    let offer = world.offer(1, "offer.chain", cashback(10)).await;
    world.completes(&completed(1, 1_000)).await;
    world.gives_back(1, 2, 1_000).await;
    assert_eq!(held(&world), "cancelled 0 0");
    world.gives_back(2, 3, 400).await;
    assert_eq!(
        (held(&world), world.budget(&offer)),
        ("pending 4 0".into(), "0 4".into())
    );
    world.gives_back(3, 4, 400).await;
    assert_eq!(
        (held(&world), world.budget(&offer)),
        ("cancelled 0 0".into(), "0 0".into())
    );
    // More than was refunded gives no more than the payment earned.
    world.gives_back(4, 5, 9_000).await;
    assert_eq!(
        (held(&world), world.budget(&offer)),
        ("pending 10 0".into(), "0 10".into())
    );
    // The chain may arrive from its far end.
    world.gives_back(21, 22, 400).await;
    world.gives_back(1, 21, 1_000).await;
    assert_eq!(held(&world), "pending 10 0");
    let linked = Linked {
        source: movement(30),
        link: movement(30),
        amount: xaf(1),
    };
    let mut context = world.context();
    let said = world.module.movement_linked(&mut context, &linked).await;
    assert!(said.is_err(), "a movement gives nothing back of itself");
}

/// `count` offers like the offer `from`, with IDs that end in `tail`, changed as told.
fn more_offers(world: &World, from: &str, tail: &str, count: u32, set: &str) {
    world.seed(
        "market.offer",
        &format!(
            "INSERT INTO market.offer SELECT (jsonb_populate_record(o, jsonb_build_object('id',
                'ofr_01jv000000e0080000000' || '{tail}' || lpad(n::text, 3, '0'))
                || '{set}'::jsonb)).* FROM market.offer AS o, generate_series(1, {count}) AS n
             WHERE o.id = '{from}'"
        ),
    );
}

// Verifies: MKT-070, MKT-072, LIM-001.
#[tokio::test(flavor = "multi_thread")]
async fn a_cut_of_offers_is_never_silent_and_offers_that_cannot_apply_do_not_count() {
    let world = World::new().await;
    world.offer_row("0z");
    let last = id("ofr", "0z");
    // An offer of the institution: no payment to a partner is needed.
    world.seed("market.offer", "UPDATE market.offer SET partner_id = NULL");
    // 250 offers with lower IDs that cannot apply to this payment.
    more_offers(&world, &last, "0a", 250, r#"{"min_amount": 5000}"#);
    world.completes(&completed(1, 1_000)).await;
    assert_eq!(world.one("SELECT offer_id FROM market.benefit"), last);
    assert_eq!(world.others.alerts(), Vec::<&str>::new());
    more_offers(&world, &last, "0b", 200, "{}");
    world.completes(&completed(2, 1_000)).await;
    let source = movement(2);
    let granted = format!("SELECT count(*) FROM market.benefit WHERE source_movement = '{source}'");
    assert_eq!(world.one(&granted), "200");
    assert_eq!(world.others.alerts(), ["offers_cut"]);
}

// Verifies: MKT-121. Example: a call that was deleted cannot be taken again.
#[tokio::test(flavor = "multi_thread")]
async fn old_calls_are_deleted_and_cannot_be_repeated() {
    let world = World::new().await;
    let print = "ab".repeat(32);
    let partner = id("ptn", "0a");
    world.seed(
        "market.partner_key",
        &format!(
            "INSERT INTO market.partner_key (fingerprint, partner_id, environment, cause_id)
             VALUES ('{print}', '{partner}', 'live', gen_random_uuid())"
        ),
    );
    world.seed(
        "market.partner_call",
        &format!(
            "INSERT INTO market.partner_call (fingerprint, signed_at, request_key, cause_id)
             SELECT '{print}', transaction_timestamp() - age, 'k', gen_random_uuid()
             FROM unnest(ARRAY[interval '2 hours', interval '61 minutes',
                 interval '14 minutes', interval '0']) AS age"
        ),
    );
    let mut context = world.context();
    assert_eq!(world.module.forget_calls(&mut context).await.unwrap(), 2);
    assert_eq!(world.module.forget_calls(&mut context).await.unwrap(), 0);
    assert_eq!(world.one("SELECT count(*) FROM market.partner_call"), "2");
    // What was deleted is refused by its age, also with the widest window that is asked for.
    let again = world
        .as_module(&format!(
            "SELECT coalesce(market.take_call('{print}',
                transaction_timestamp() - interval '61 minutes', 'k', 100000), 'refused')"
        ))
        .unwrap();
    assert!(again.lines().any(|line| line == "refused"), "{again}");
    let delete = world.as_module("DELETE FROM market.partner_call");
    assert!(delete.is_err_and(|error| error.contains("42501")));
}
