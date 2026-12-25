// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database refuses whoever asks, written as the role of the module.

use crate::world::{OWNER, World};

/// The error of one statement of the module's role.
fn refused(world: &World, statement: &str) -> String {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'trust.KeepStop',
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE trust_write";
    let done = world
        .db
        .psql("trust", &["BEGIN", cause, role, statement, "COMMIT"]);
    done.unwrap_err()
}

pub(crate) fn assert_refused(world: &World, statement: &str, code: &str, text: &str) {
    let error = refused(world, statement);
    assert!(
        error.contains(code) && error.contains(text),
        "{statement}: {error}"
    );
}

// Verifies: TRS-012, TRS-017, TRS-019.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_ends_only_through_a_lift_after_its_time_with_both_answers() {
    let world = World::new().await;
    world.stop().await;
    let none = "UPDATE trust.protection SET stop_state = 'none', stop_at = NULL, stop_by = NULL,
                stop_reason = NULL, stop_channel = NULL";
    assert_refused(&world, none, "WC003", "no way from active to none");
    for change in [
        "stop_at = now()",
        "stop_device = NULL",
        "stop_by = 'helper'",
    ] {
        let statement = format!("UPDATE trust.protection SET {change}");
        assert_refused(
            &world,
            &statement,
            "WC003",
            "a stop and a lift do not change",
        );
    }
    let undo = "UPDATE trust.protection SET stop_state = 'lifting', lift_no = lift_no + 1,
                lift_way = 'branch', lift_at = now(), lift_staff = gen_random_uuid()";
    assert_refused(&world, undo, "23514", "violates check constraint");
    // A finger on the phone lifts nothing (ADR W-0022).
    let weak = "UPDATE trust.protection SET stop_state = 'lifting', lift_no = lift_no + 1,
                lift_way = 'own_phone', lift_at = now(), lift_person = party_id,
                lift_device = gen_random_uuid(), lift_approval = gen_random_uuid(),
                lift_strength = 'approve', lift_content = 'x', lift_session = gen_random_uuid()";
    assert_refused(&world, weak, "23514", "own_lift_is_strong");
    let same = "UPDATE trust.protection SET stop_state = 'lifting', lift_no = lift_no + 1,
                lift_way = 'branch', lift_at = now(),
                lift_staff = '00000000-0000-4000-8000-000000000001',
                lift_second = '00000000-0000-4000-8000-000000000001'";
    assert_refused(&world, same, "23514", "violates check constraint");
    world.lift(OWNER.plus(1)).await.unwrap();
    let end = "UPDATE trust.protection SET stop_state = 'none', stop_at = NULL, stop_by = NULL,
               stop_reason = NULL, stop_channel = NULL, lift_way = NULL, lift_at = NULL,
               lift_risk_ok = true, lift_watch_ok = true";
    assert_refused(&world, end, "WC003", "a lift ends after its time");
    // Sent and due, but the watch has not answered.
    world.pass_time();
    world.force(
        "protection",
        "UPDATE trust.protection SET lift_sent_at = now(), unsettled_until = now()",
    );
    let half = end.replace("lift_watch_ok = true", "lift_watch_ok = false");
    assert_refused(&world, &half, "WC003", "a lift ends after its time");
    let sooner = "UPDATE trust.protection SET lift_at = now() - interval '1 h'";
    assert_refused(&world, sooner, "WC003", "a stop and a lift do not change");
    assert_refused(
        &world,
        "DELETE FROM trust.protection",
        "42501",
        "permission denied",
    );
    assert_eq!(world.state(), "lifting");
}

// Verifies: TRS-010, TRS-011, TRS-016, TRS-003.
#[tokio::test(flavor = "multi_thread")]
async fn steps_codes_and_put_off_points_keep_their_rules() {
    let world = World::new().await;
    world.stub.state().silent.insert((None, "payments"));
    let _ = world.set_as(OWNER, crate::calls::nothing()).await;
    let skipped = "UPDATE trust.stop_step SET state = 'not_needed', done_at = now()
                   WHERE step = 'payments'";
    assert_refused(&world, skipped, "23514", "violates check constraint");
    // While a call of a lift may arrive, an answer to an earlier call does not count.
    world.force(
        "protection",
        "UPDATE trust.protection SET unsettled_until = now() + interval '1 h'",
    );
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'trust.KeepStop',
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    world
        .db
        .psql(
            "trust",
            &[
                "BEGIN",
                cause,
                "SET LOCAL ROLE trust_write",
                "UPDATE trust.stop_step SET state = 'done', done_at = now(), sent_at = now()
             WHERE step = 'payments'",
                "COMMIT",
            ],
        )
        .unwrap();
    assert!(world.steps().contains("payments:repeating"));
    let lower = "UPDATE trust.protection SET unsettled_until = now() - interval '1 h'";
    assert_refused(&world, lower, "WC003", "a call of a lift may still arrive");
    let short = "INSERT INTO trust.stop_code (party_id, code_mac)
                 VALUES (gen_random_uuid(), convert_to('12345678', 'UTF8'))";
    assert_refused(&world, short, "23514", "violates check constraint");
    for (point, days) in [("open_report_or_stop", 1), ("pin", 91)] {
        let put = format!(
            "INSERT INTO trust.put_off (party_id, point, until)
             VALUES (gen_random_uuid(), '{point}', now() + interval '{days} days')"
        );
        assert_refused(&world, &put, "23514", "violates check constraint");
    }
}
