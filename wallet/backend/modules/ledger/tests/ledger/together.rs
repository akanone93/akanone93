// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Several changes that are stored together or not at all.

use ledger::{
    Change, ChangeResult, Fault, HoldEnding, HoldPlacement, LedgerHoldExtension, LedgerHoldRelease,
};

use crate::holds::intent;
use crate::world::{World, money, refusal};

impl World {
    async fn all(&self, key: &str, changes: &[Change]) -> Result<Vec<ChangeResult>, Fault> {
        let intent = intent("movement", key);
        self.change("ledger.PostAll", async |ledger, tx| {
            ledger.post_all(tx, &intent, changes).await
        })
        .await
    }
}

// Verifies: LED-023.
#[tokio::test(flavor = "multi_thread")]
async fn several_changes_are_stored_all_or_none() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let old = world.held("h", wallet, 100).await;
    let end = world.later(3_600_000);
    let placement = |units| {
        Change::Placement(HoldPlacement {
            account_id: wallet,
            amount: money(units),
            movement_id: world.movement(),
            expires_at: end,
            ending: HoldEnding::Decision,
        })
    };
    let changes = [
        Change::Posting(world.transfer("a", wallet, bank, 50)),
        placement(20),
        Change::Extension(LedgerHoldExtension {
            hold_id: old,
            expires_at: world.later(7_200_000),
        }),
        Change::Release(LedgerHoldRelease {
            hold_id: old,
            amount: Some(money(30)),
        }),
        Change::Posting(world.transfer("b", wallet, bank, 10)),
    ];
    let before = world.stored();
    for bad in [
        Change::Posting(world.transfer("c", wallet, bank, 9_999)),
        placement(9_999),
        Change::Release(LedgerHoldRelease {
            hold_id: old,
            amount: Some(money(101)),
        }),
    ] {
        let mut with_bad = changes.to_vec();
        with_bad.push(bad);
        assert!(world.all("all", &with_bad).await.is_err());
        assert_eq!(world.stored(), before, "nothing of the others either");
    }
    assert_eq!(
        refusal(world.all("all", &[]).await),
        "InvalidRequest { field: \"changes\" }"
    );
    let results = world.all("all", &changes).await.unwrap();
    assert_eq!(results.len(), 5);
    assert_eq!(world.amounts(wallet).await, (440, 90, 350));
    let after = world.stored();
    assert_eq!(world.all("all", &changes).await.unwrap(), results);
    assert_eq!(world.stored(), after, "a repeat changes nothing");
    world.agrees();
}
