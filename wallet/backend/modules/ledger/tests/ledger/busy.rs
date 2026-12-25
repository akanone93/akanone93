// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Busy accounts: credits do not wait, and the roll-up makes them available.

use kit_ids::LedgerAccountId;

use crate::world::{World, refusal};

impl World {
    pub(crate) async fn mark(&self, account: LedgerAccountId, busy: bool) {
        self.change("ledger.SetBusy", async |ledger, tx| {
            ledger.set_busy(tx, account, busy).await
        })
        .await
        .unwrap();
    }

    pub(crate) async fn roll_up(&self) -> u64 {
        self.change("ledger.RollUp", async |ledger, tx| {
            ledger.roll_up(tx, None).await
        })
        .await
        .unwrap()
    }
}

// Verifies: LED-040, LED-041, LED-042.
#[tokio::test(flavor = "multi_thread")]
async fn a_credit_does_not_wait_and_counts_as_available_after_the_roll_up() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let shop = world.account("2000").await;
    world.mark(shop, true).await;
    // One credit is open in its transaction while another one is made from start to end.
    let first = ledger::PostRequest {
        posting: world.transfer("one", wallet, shop, 10),
    };
    let second = world.transfer("two", bank, shop, 20);
    let stored = world
        .change("ledger.Post", async |ledger, tx| {
            let held = ledger.post(tx, &first).await?;
            let other = world.post(&second).await?;
            Ok((held, other))
        })
        .await
        .unwrap();
    assert_eq!(stored.0.lines[1].account_seq, None);
    assert_eq!(stored.1.lines[1].balance_after, None);
    assert_eq!(world.amounts(shop).await, (30, 0, 0));
    let before = world.stored();
    let spend = world.transfer("early", shop, wallet, 1);
    assert_eq!(
        refusal(world.post(&spend).await),
        "WLT-1003 INSUFFICIENT_FUNDS"
    );
    assert_eq!(world.stored(), before);
    assert_eq!(world.roll_up().await, 2);
    assert_eq!(world.roll_up().await, 0);
    assert_eq!(world.amounts(shop).await, (30, 0, 30));
    let more = world.transfer("late", shop, wallet, 31);
    assert_eq!(
        refusal(world.post(&more).await),
        "WLT-1003 INSUFFICIENT_FUNDS"
    );
    world.post(&spend).await.unwrap();
    assert_eq!(world.amounts(shop).await, (29, 0, 29));
    world.agrees();
}

// Verifies: LED-043.
#[tokio::test(flavor = "multi_thread")]
async fn marking_and_unmarking_keeps_the_balance() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let shop = world.account("2000").await;
    world.mark(shop, true).await;
    for round in 0..3 {
        let posting = world.transfer(&format!("p{round}"), wallet, shop, 10);
        world.post(&posting).await.unwrap();
    }
    world.mark(shop, false).await;
    assert_eq!(world.amounts(shop).await, (30, 0, 30), "rolled up with it");
    let direct = world.transfer("d", bank, shop, 5);
    let journal = world.post(&direct).await.unwrap();
    assert_eq!(journal.lines[1].account_seq, Some(4));
    world.mark(shop, true).await;
    assert_eq!(world.amounts(shop).await, (35, 0, 35));
    world.agrees();
}
