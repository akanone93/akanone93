// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The seal: blocks, their verification against every kind of change, and the roots.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use ledger::{Fault, SealReport};

use crate::keys::{TestKey, TestWatch};
use crate::world::World;

impl World {
    pub(crate) async fn seal(&self) -> Result<usize, Fault> {
        self.ledger.seal_next(&mut self.context()).await
    }

    pub(crate) async fn verify(&self, anchor: Option<[u8; 32]>) -> SealReport {
        let mut context = self.context();
        self.ledger
            .verify_seal(&mut context, 1, anchor)
            .await
            .unwrap()
    }

    /// Changes rows as somebody does who came past every function and trigger.
    pub(crate) fn tamper(&self, statement: &str) {
        let off = "DO $$ DECLARE t text; BEGIN
            FOR t IN SELECT relname FROM pg_class WHERE relnamespace = 'ledger'::regnamespace
                AND relkind IN ('r', 'p') LOOP
                EXECUTE format('ALTER TABLE ledger.%I DISABLE TRIGGER ALL', t);
            END LOOP; END $$";
        let on = off.replace("DISABLE", "ENABLE");
        self.db.psql("postgres", &[off, statement, &on]).unwrap();
    }

    /// Three blocks of two journals each.
    async fn sealed() -> Self {
        let world = Self::new().await;
        let (wallet, bank) = world.funded(10_000).await;
        for block in 0..3 {
            for n in 0..2 {
                if block + n > 0 {
                    let key = format!("seal/{block}/{n}");
                    let posting = world.transfer(&key, wallet, bank, 7);
                    world.post(&posting).await.unwrap();
                }
            }
            assert_eq!(world.seal().await.unwrap(), 2);
        }
        world
    }
}

/// The journal at a place of a block, as a condition on `journal_id`.
fn at(block: u8, place: u8) -> String {
    format!(
        "(SELECT journal_id FROM ledger.block_journal WHERE block_no = {block} AND place = {place})"
    )
}

// Verifies: LED-070, LED-071, LED-073.
// Example: LED-073/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_verification_names_the_first_wrong_block() {
    let amount = format!(
        "UPDATE ledger.line SET amount = amount + 1 WHERE journal_id = {};
         UPDATE ledger.balance SET booked_debit = booked_debit + 1, booked_credit =
             booked_credit + 1",
        at(2, 1)
    );
    let removed = format!(
        "CREATE TEMP TABLE gone AS SELECT {} AS id;
         DELETE FROM ledger.line WHERE journal_id IN (SELECT id FROM gone);
         DELETE FROM ledger.journal WHERE id IN (SELECT id FROM gone);
         DELETE FROM ledger.block_journal WHERE journal_id IN (SELECT id FROM gone)",
        at(2, 2)
    );
    let moved = format!(
        "UPDATE ledger.block_journal SET block_no = 3, place = 3 WHERE journal_id = {}",
        at(1, 2)
    );
    let swapped = "UPDATE ledger.block_journal SET place = 3 - place WHERE block_no = 2";
    let other_time = format!(
        "UPDATE ledger.journal SET posted_at = posted_at + interval '1 microsecond' WHERE id = {}",
        at(3, 1)
    );
    let cases = [
        (amount.as_str(), 2),
        (removed.as_str(), 2),
        (moved.as_str(), 1),
        (swapped, 2),
        (other_time.as_str(), 3),
        ("DELETE FROM ledger.block WHERE block_no = 2", 2),
        (
            "UPDATE ledger.block SET key_name = 'other' WHERE block_no = 2",
            2,
        ),
    ];
    for (change, block) in cases {
        let world = World::sealed().await;
        assert!(world.verify(None).await.is_unbroken());
        world.tamper(change);
        let found = world.verify(None).await.first_wrong_block;
        assert_eq!(found, Some(block), "{change}");
    }
}

// Verifies: LED-073.
#[tokio::test(flavor = "multi_thread")]
async fn an_added_journal_and_a_chain_written_anew_or_cut_are_found() {
    let world = World::sealed().await;
    world.tamper(
        "CREATE TEMP TABLE copy AS SELECT * FROM ledger.journal LIMIT 1;
         UPDATE copy SET id = '01900000-0000-7000-8000-000000000001', source_key = 'added';
         INSERT INTO ledger.journal SELECT * FROM copy",
    );
    let report = world.verify(None).await;
    assert_eq!(report.first_wrong_block, None);
    assert_eq!(report.loose_journals.len(), 1);
    // Naming a block that no verification reads does not hide it.
    for no in [0, -1] {
        world.tamper(&format!(
            "DELETE FROM ledger.block_journal WHERE block_no < 1;
             INSERT INTO ledger.block_journal (journal_id, business_date, block_no, place, cause_id)
             SELECT id, business_date, {no}, 1, cause_id FROM ledger.journal
             WHERE source_key = 'added'"
        ));
        assert_eq!(
            world.verify(None).await.loose_journals.len(),
            1,
            "block {no}"
        );
    }

    // Every plain hash is computed anew over changed amounts; only the key is missing.
    let world = World::sealed().await;
    world.tamper(
        "UPDATE ledger.line SET amount = amount + 1;
         INSERT INTO ledger.unsealed (journal_id, business_date, posted_at, cause_id)
             SELECT id, business_date, posted_at, cause_id FROM ledger.journal;
         DELETE FROM ledger.block_journal; DELETE FROM ledger.block",
    );
    let forger = world.ledger.clone();
    let forger = forger.with_chain_key(Arc::new(TestKey::new("forger")));
    assert_eq!(forger.seal_next(&mut world.context()).await.unwrap(), 6);
    assert_eq!(world.verify(None).await.first_wrong_block, Some(1));

    // The newest block is cut off with everything that names it.
    let world = World::sealed().await;
    let watch = TestWatch::default();
    let mut context = world.context();
    world.ledger.hand_roots(&mut context, &watch).await.unwrap();
    let head = watch.seen.lock().unwrap()[0].head;
    world.tamper(
        "DELETE FROM ledger.line WHERE journal_id IN
             (SELECT journal_id FROM ledger.block_journal WHERE block_no = 3);
         DELETE FROM ledger.journal WHERE id IN
             (SELECT journal_id FROM ledger.block_journal WHERE block_no = 3);
         DELETE FROM ledger.block_journal WHERE block_no = 3;
         DELETE FROM ledger.block WHERE block_no = 3",
    );
    assert_eq!(world.verify(None).await.first_wrong_block, Some(3));
    world.tamper("DELETE FROM ledger.root");
    assert!(world.verify(None).await.is_unbroken());
    assert_eq!(world.verify(Some(head)).await.first_wrong_block, Some(3));
}

// Verifies: LED-070, LED-072, LED-074.
#[tokio::test(flavor = "multi_thread")]
async fn without_key_and_watch_posting_goes_on_and_both_catch_up_without_a_gap() {
    let world = World::new().await;
    let key = Arc::new(TestKey::new("chain-1"));
    let watch = TestWatch::default();
    let mut ledger = world.ledger.clone().with_chain_key(key.clone());
    let (wallet, bank) = world.funded(100).await;
    key.down.store(true, Ordering::SeqCst);
    assert!(ledger.seal_next(&mut world.context()).await.is_err());
    world
        .post(&world.transfer("a", wallet, bank, 1))
        .await
        .unwrap();
    key.down.store(false, Ordering::SeqCst);
    assert_eq!(ledger.seal_next(&mut world.context()).await.unwrap(), 2);

    watch.down.store(true, Ordering::SeqCst);
    let mut context = world.context();
    assert!(ledger.hand_roots(&mut context, &watch).await.is_err());
    world
        .post(&world.transfer("b", wallet, bank, 1))
        .await
        .unwrap();
    assert_eq!(ledger.seal_next(&mut context).await.unwrap(), 1);
    assert!(!ledger.seal_delay(&mut context).await.unwrap().root);
    world.tamper("UPDATE ledger.root SET made_at = made_at - interval '16 minutes'");
    assert!(ledger.seal_delay(&mut context).await.unwrap().root);
    watch.down.store(false, Ordering::SeqCst);
    assert_eq!(ledger.hand_roots(&mut context, &watch).await.unwrap(), 2);
    {
        let seen = watch.seen.lock().unwrap();
        assert_eq!(
            (seen[0].n, seen[0].count, seen[1].n, seen[1].count),
            (1, 2, 2, 3)
        );
        assert_eq!(seen[1].previous, seen[0].head);
        assert_eq!(seen[0].previous, [0; 32]);
    }
    assert_eq!(world.events("blockSealed"), "2");

    // A line of a busy account is sealed with the place that the roll-up gave it.
    let busy = world.busy_account().await;
    world
        .post(&world.transfer("c", bank, busy, 1))
        .await
        .unwrap();
    ledger = ledger.with_chain_key(key);
    assert_eq!(ledger.seal_next(&mut context).await.unwrap(), 0);
    world.roll_up().await;
    assert_eq!(ledger.seal_next(&mut context).await.unwrap(), 1);
    assert!(world.verify(None).await.is_unbroken());
}
