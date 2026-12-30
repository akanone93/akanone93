// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The float of an agent stays up to its ceiling.

use settlement::*;

use crate::faults::resume;
use crate::world::{World, agreement, line};
use crate::{approve, state};

const ACCOUNT: &str = "xac_01m8qedc00e008000000000001";

// Verifies: STL-031.
#[tokio::test]
async fn only_the_float_above_the_ceiling_is_paid_and_none_below_it() {
    let world = World::new().await;
    let mut agreed = agreement(10_000, 0);
    agreed.float_ceiling = Some(-1);
    (agreed.to_wallet, agreed.destination_id) = (false, Some(ACCOUNT.to_owned()));
    let mut context = world.context();
    let stored = world.module.put_agreement(&mut context, &agreed).await;
    assert_eq!(stored.unwrap(), Err(Refused("float_ceiling")));
    let mut wallet = agreement(10_000, 0);
    wallet.float_ceiling = Some(100_000);
    let stored = world.module.put_agreement(&mut context, &wallet).await;
    assert_eq!(stored.unwrap(), Err(Refused("float_ceiling")));
    agreed.float_ceiling = Some(100_000);
    let stored = world.module.put_agreement(&mut context, &agreed).await;
    assert_eq!(stored.unwrap(), Ok(1));
    world.parts.state().lines = vec![line(1, 500_000, 0, 0)];
    let id = world.cut().await.unwrap();
    assert!(approve(&world, &id, 1, SettlementBatchDecision::Release).await);
    resume(&world).await;
    assert_eq!(state(&world, &id), "paid");
    // The agent spends float, then pays in: below the ceiling, above it by less than the
    // minimum, and above both.
    let spent = Line {
        kind: SettlementLineKind::Correction,
        ..line(2, -30_000, 0, 0)
    };
    for next in [spent, line(3, 35_000, 0, 0), line(4, 45_000, 0, 0)] {
        world.parts.state().lines.push(next);
        world.cut().await.unwrap();
    }
    let rows = world.ask(
        "SELECT carried_in, payout, carried_out, float_kept FROM settlement.batch \
         WHERE state <> 'open' ORDER BY number",
    );
    let want = "0|400000|0|100000\n100000|0|0|70000\n70000|0|5000|100000\n105000|50000|0|100000";
    assert_eq!(rows, want);
    let paid: i64 = world.parts.state().submitted.iter().map(|s| s.1).sum();
    assert_eq!(paid + 100_000, 500_000 - 30_000 + 35_000 + 45_000);
    let below = world.refused("UPDATE settlement.batch SET float_kept = 0 WHERE number = 4");
    let fixed = below.contains("fixed at its cut-off") || below.contains("finished");
    assert!(fixed, "{below}");
}
