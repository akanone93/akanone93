// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The proof: every check, the blocking of accounts and the role that only reads.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use kit_ids::LedgerAccountId;
use ledger::LedgerProofKind::{Full, Partial};
use ledger::{LedgerAccountStatus, LedgerProof, LedgerProofKind, LedgerProofResult};

use crate::keys::TestKey;
use crate::world::{World, refusal};

impl World {
    pub(crate) async fn busy_account(&self) -> LedgerAccountId {
        let mut request = self.request("2400");
        request.busy = true;
        self.open(request).await.unwrap().id
    }

    pub(crate) async fn start_proof(&self, kind: LedgerProofKind) -> u64 {
        self.change("ledger.RunProof", async |ledger, tx| {
            ledger.start_proof(tx, kind, None, None).await
        })
        .await
        .unwrap()
    }

    pub(crate) async fn prove(&self, kind: LedgerProofKind) -> LedgerProof {
        let number = self.start_proof(kind).await;
        let mut context = self.context();
        self.ledger.check_proof(&mut context, number).await.unwrap()
    }
}

fn checks(proof: &LedgerProof) -> Vec<&str> {
    let mut checks: Vec<&str> = proof.differences.iter().map(|d| d.check.as_str()).collect();
    checks.dedup();
    checks
}

/// Money moved over two days, with a hold, a busy account and a closed day.
async fn books() -> (World, LedgerAccountId, LedgerAccountId) {
    let world = World::new().await;
    let (wallet, bank) = world.funded(1_000).await;
    let busy = world.busy_account().await;
    world
        .post(&world.transfer("fee", wallet, busy, 30))
        .await
        .unwrap();
    world.roll_up().await;
    world.seal().await.unwrap();
    world.turn("2026-03-11").await;
    let mut context = world.context();
    let left = world
        .ledger
        .close_days(&mut context, core::time::Duration::ZERO)
        .await;
    assert_eq!(left.unwrap(), Vec::new());
    world
        .post(&world.transfer("back", bank, wallet, 5))
        .await
        .unwrap();
    world
        .post(&world.transfer("waits", wallet, busy, 2))
        .await
        .unwrap();
    (world, wallet, bank)
}

// Verifies: LED-060, LED-061, LED-062.
#[tokio::test(flavor = "multi_thread")]
async fn right_books_prove_in_full_and_in_part() {
    let (world, ..) = books().await;
    let before = world.stored();
    for kind in [Full, Partial] {
        let proof = world.prove(kind).await;
        assert_eq!(checks(&proof), Vec::<&str>::new(), "{kind:?}");
        assert_eq!(proof.result, LedgerProofResult::Succeeded);
        assert!(proof.finished_at.is_some());
    }
    assert_eq!(world.events("proofFailed"), "0");
    // Only the events of the two proofs were added.
    assert_ne!(world.stored(), before);
}

// Verifies: LED-060, LED-063.
// Example: LED-063/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_balance_changed_by_hand_is_named_and_blocks_the_account() {
    let (world, wallet, bank) = books().await;
    let held = world.amounts(wallet).await;
    world.tamper(
        "UPDATE ledger.balance SET booked_credit = booked_credit + 500
         WHERE account_id = (SELECT id FROM ledger.account WHERE code = '2000')",
    );
    let proof = world.prove(Partial).await;
    assert_eq!(proof.result, LedgerProofResult::Failed);
    assert_eq!(checks(&proof), ["balance_credit", "zero_sum"]);
    let named = &proof.differences[0];
    assert_eq!(named.account_id, Some(wallet));
    let (expected, found) = (named.expected.unwrap(), named.found.unwrap());
    assert_eq!(found.minor_units() - expected.minor_units(), 500);
    let account = world.balance(wallet).await;
    assert_eq!(account.available.minor_units(), held.2 + 500);
    assert_eq!(world.status(wallet), "blocked");
    assert_eq!(world.status(bank), "open");
    assert_eq!(world.events("proofFailed"), "1");
    assert_eq!(world.events("accountStatusChanged"), "1");
    let refused = world.post(&world.transfer("x", wallet, bank, 1)).await;
    assert!(refusal(refused).contains("BLOCKED"));
    let _ = LedgerAccountStatus::Blocked;
}

/// One change by hand for each check: the proof that looks, the change and the check.
fn broken_books() -> Vec<(ledger::LedgerProofKind, String, &'static str)> {
    let wallet = "(SELECT id FROM ledger.account WHERE code = '2000')";
    let balance =
        |set: &str| format!("UPDATE ledger.balance SET {set} WHERE account_id = {wallet}");
    vec![
        (Partial, balance("held = 1"), "held_total"),
        (Partial, balance("last_seq = last_seq + 1"), "sequence"),
        (
            Partial,
            format!(
                "ALTER TABLE ledger.balance DROP CONSTRAINT balance_not_below_policy; {}",
                balance("booked_debit = booked_debit + 5000")
            ),
            "policy",
        ),
        (
            Full,
            "UPDATE ledger.line SET amount = amount + 1 WHERE side = 'debit'".to_owned(),
            "journal_balanced",
        ),
        (
            Full,
            "UPDATE ledger.day_balance SET booked_credit = booked_credit + 1".to_owned(),
            "day_balance",
        ),
        (
            Full,
            "UPDATE ledger.day_total SET credit = credit + 1".to_owned(),
            "day_total",
        ),
        (
            Full,
            "UPDATE ledger.day SET journals = journals + 1 WHERE state = 'closed'".to_owned(),
            "day_journals",
        ),
        (
            Full,
            "DELETE FROM ledger.pending_line".to_owned(),
            "balance_credit",
        ),
        (
            Partial,
            "UPDATE ledger.line SET account_seq = account_seq + 7
             WHERE account_seq IS NOT NULL AND business_date = '2026-03-11'"
                .to_owned(),
            "sequence",
        ),
        (
            Full,
            "UPDATE ledger.line SET amount = amount + 1 WHERE business_date = '2026-03-10'"
                .to_owned(),
            "seal_block:1",
        ),
    ]
}

// Verifies: LED-060, LED-063.
#[tokio::test(flavor = "multi_thread")]
async fn every_check_finds_what_it_is_for() {
    for (kind, change, check) in broken_books() {
        let (world, ..) = books().await;
        world.tamper(&change);
        let proof = world.prove(kind).await;
        assert!(
            checks(&proof).contains(&check),
            "{change}: {:?}",
            checks(&proof)
        );
        assert!(
            proof.differences.iter().any(|d| d.account_id.is_some()) || check.starts_with("day_")
        );
    }
}

// Verifies: LED-062, LED-074.
#[tokio::test(flavor = "multi_thread")]
async fn a_proof_waits_for_the_key_and_is_finished_once() {
    let (world, ..) = books().await;
    let key = Arc::new(TestKey::new("chain-1"));
    key.down.store(true, Ordering::SeqCst);
    let ledger = world.ledger.clone().with_chain_key(key.clone());
    let number = world.start_proof(Full).await;
    let mut context = world.context();
    assert!(ledger.check_proof(&mut context, number).await.is_err());
    let read = world
        .context()
        .read(async |rx| ledger.get_proof(rx, number).await)
        .await;
    assert_eq!(read.unwrap().result, LedgerProofResult::Running);
    // A proof without a result is not the newest that somebody asks for.
    let before = world
        .context()
        .read(async |rx| ledger.newest_proof(rx).await)
        .await;
    assert_ne!(before.ok(), Some(number));
    key.down.store(false, Ordering::SeqCst);
    let events = world.events("proofSucceeded");
    let (mut one, mut two) = (world.context(), world.context());
    let (first, second) = tokio::join!(
        ledger.check_proof(&mut one, number),
        ledger.check_proof(&mut two, number)
    );
    assert_eq!(first.unwrap(), second.unwrap());
    let after: u32 = world.events("proofSucceeded").parse().unwrap();
    assert_eq!(after, events.parse::<u32>().unwrap() + 1);
    let newest = world
        .context()
        .read(async |rx| ledger.newest_proof(rx).await)
        .await;
    assert_eq!(newest.unwrap(), number);
}
