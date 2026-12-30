// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The choice for first payments, and what the database refuses whoever asks.

use core::time::Duration;

use kit_contract::Caller;
use trust::TrustFirstPayment;

use crate::database::assert_refused;
use crate::people::{first, of};
use crate::world::{OTHER, OWNER, Who, World, hex, party};

// Verifies: TRS-030, TRS-036.
#[tokio::test(flavor = "multi_thread")]
async fn a_looser_choice_for_first_payments_waits_and_dies_with_its_withdrawal() {
    let world = World::new().await;
    let off = first(TrustFirstPayment::Off, None);
    assert_eq!(world.choose(OWNER, off.clone()).await, Ok(false));
    assert_eq!(world.last_order().first_payment, TrustFirstPayment::Off);
    let at_once = first(TrustFirstPayment::AtOnce, None);
    let session = world.choose(OWNER, at_once.clone()).await;
    assert_eq!(session, Err("WLT-0012".to_owned()));
    world.stub.state().protective = None;
    let unknown = world.choose(OWNER.plus(1), at_once.clone()).await;
    assert_eq!(unknown, Err("WLT-0010".to_owned()));
    world.stub.restore();
    world.stub.state().floor = Some(Duration::from_hours(2));
    let below = world.choose(OWNER.plus(1), at_once.clone()).await;
    assert_eq!(below, Err("WLT-0002".to_owned()));
    world.stub.restore();
    world.stub.state().standing.as_mut().unwrap().quiet = true;
    let new_phone = world.choose(OWNER.plus(1), at_once.clone()).await;
    assert_eq!(new_phone, Err("WLT-2404".to_owned()));
    world.stub.restore();

    assert_eq!(world.choose(OWNER.plus(2), at_once.clone()).await, Ok(true));
    let twice = world.choose(OWNER.plus(3), at_once.clone()).await;
    assert_eq!(twice, Err("WLT-2413".to_owned()));
    world.resume().await;
    let shown = world.protections().await;
    assert_eq!(shown.first_payment, TrustFirstPayment::Off);
    assert_eq!(shown.pending_first_payment, Some(TrustFirstPayment::AtOnce));
    // The present choice again withdraws what waits.
    assert_eq!(world.choose(OWNER, off).await, Ok(false));
    world.loosen_time();
    world.resume().await;
    assert_eq!(
        world.protections().await.first_payment,
        TrustFirstPayment::Off
    );

    let wait = first(TrustFirstPayment::Wait, Some("2 h"));
    assert_eq!(world.choose(OWNER.plus(4), wait).await, Ok(true));
    world.loosen_time();
    world.resume().await;
    let shown = world.protections().await;
    assert_eq!(shown.first_payment, TrustFirstPayment::Wait);
    assert_eq!(shown.first_payment_wait.unwrap().as_str(), "7200 s");
    assert_eq!(world.last_order().wait, Some(Duration::from_hours(2)));
}

// Verifies: TRS-030.
#[tokio::test(flavor = "multi_thread")]
async fn a_stricter_choice_that_risk_has_not_taken_stays_unknown_and_is_repeated() {
    let world = World::new().await;
    world.stub.state().protected = None;
    let off = first(TrustFirstPayment::Off, None);
    let found = world.choose(OWNER, off).await;
    assert_eq!(found, Err("unknown WLT-0011".to_owned()));
    world.stub.restore();
    world.force("choice", "UPDATE trust.choice SET send_next_at = now()");
    world.resume().await;
    assert_eq!(world.last_order().first_payment, TrustFirstPayment::Off);
    assert_eq!(world.ask("SELECT send_no = sent_no FROM trust.choice"), "t");
    let business = Who {
        role: Caller::Business,
        ..OWNER
    };
    // What a manager chooses holds for the company, and never for the person.
    let before = world.ask("SELECT md5(c::text) FROM trust.choice AS c");
    let company = world
        .choose(business, first(TrustFirstPayment::Off, None))
        .await;
    assert!(company.is_ok(), "{company:?}");
    let kept = format!("SELECT count(*) FROM trust.choice AS c WHERE md5(c::text) = '{before}'");
    assert_eq!(world.ask(&kept), "1");
    assert_eq!(world.ask("SELECT count(*) FROM trust.choice"), "2");
}

// Verifies: TRS-030, TRS-031, TRS-032.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_holds_the_limits_and_the_waiting_whoever_asks() {
    let world = World::new().await;
    let active = world.trusted().await;
    let owner = hex(&party(crate::world::PERSON).to_bytes());
    let invite = |other: &str| {
        format!(
            "INSERT INTO trust.trusted_person (party_id, trusted_party_id, above_minor, currency,
                 also, state) VALUES ('{owner}', {other}, 1, 'ETB', '{{}}', 'invited')"
        )
    };
    let own = invite(&format!("'{owner}'"));
    assert_refused(&world, &own, "23514", "violates check constraint");
    let second = invite("gen_random_uuid()");
    let forced = second
        .replace("state) VALUES", "state, cause_id) VALUES")
        .replace("'invited')", "'invited', gen_random_uuid())");
    world.force("trusted_person", &forced);
    let third = invite("gen_random_uuid()");
    assert_refused(&world, &third, "WC003", "two trusted persons at most");
    let born_active = third.replace("'invited')", "'active')");
    assert_refused(&world, &born_active, "WC003", "a relation begins invited");

    let id = hex(&active.relation_id.to_bytes());
    let change =
        |set: &str| format!("UPDATE trust.trusted_person SET {set} WHERE relation_id = '{id}'");
    let higher = change("above_minor = 501");
    assert_refused(
        &world,
        &higher,
        "WC003",
        "a looser scope acts after its time",
    );
    let gone = change("state = 'ended', ended_why = 'loosened'");
    assert_refused(&world, &gone, "WC003", "no way from active to ended");
    let soon = change("state = 'leaving', ends_at = now() + interval '3 h'");
    assert_refused(&world, &soon, "WC003", "a looser choice waits");
    world.remove(OWNER.plus(3), &active, false).await.unwrap();
    assert_refused(
        &world,
        &gone,
        "WC003",
        "a looser choice acts after its time",
    );
    let earlier = change("ends_at = now()");
    assert_refused(&world, &earlier, "WC003", "a waiting change does not move");
    world.resign(of(OTHER), &active).await.unwrap();
    let dropped = change("scope_held = false");
    assert_refused(&world, &dropped, "WC003", "the scope stays");
    let back = change("state = 'active', ended_why = NULL, scope_held = false");
    assert_refused(&world, &back, "WC003", "ended is final");

    // One trusted person serves at most as many as the row says, whoever writes.
    let full = format!(
        "UPDATE trust.trusted_person SET state = 'active', active_at = now(), serves_most = 1
         WHERE trusted_party_id <> '{}' AND state = 'invited'",
        hex(&party(OTHER).to_bytes())
    );
    world.force(
        "trusted_person",
        "INSERT INTO trust.trusted_person (party_id, trusted_party_id, above_minor, currency,
                 also, state, active_at, serves_most, cause_id)
             SELECT gen_random_uuid(), trusted_party_id, 1, 'ETB', '{}', 'active', now(), 5,
                 gen_random_uuid() FROM trust.trusted_person WHERE state = 'invited'",
    );
    assert_refused(&world, &full, "WC003", "serves too many");

    world
        .choose(OWNER, first(TrustFirstPayment::Off, None))
        .await
        .unwrap();
    let open = "UPDATE trust.choice SET first_payment = 'at_once'";
    assert_refused(&world, open, "WC003", "a looser choice acts after its time");
    let waiting = "UPDATE trust.choice SET pending_first = 'at_once', pending_wait = 0,
                   pending_from = now() + interval '1 h', pending_proof = 1";
    assert_refused(&world, waiting, "WC003", "a looser choice waits");
}
