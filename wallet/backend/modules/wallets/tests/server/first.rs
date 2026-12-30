// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The first part of a change: it locks before wallet and ledger, and it may refuse.

use core::future::pending;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use kit_contract::{DbStore, Halt, Refused, Store};
use kit_db::{Digest, ProofClass};
use kit_errors::GeneralError;
use tokio::sync::Notify;
use tokio::task::JoinSet;
use wallets::WalletError;
use wallets::provider::{
    FirstPart, FirstStop, FirstThenBook, PostRequest, ProviderPlace, ProviderPosting,
    ProviderResult, op,
};

use crate::provider::{became, funded, handed_on, post, provider, transfer};
use crate::world::{World, code, key};

mod counted {
    #![allow(dead_code)]
    kit_db::module!(
        /// The counter stands beside the tables of the wallets.
        pub(crate) CounterModule = "wallet"
    );
    kit_db::queries! {
        module = "wallet", list = COUNTER;
        /// One more, unless it is full.
        write Take = "tests/server/take.sql": () -> (i64);
    }
}

/// A limit that the calling module counts in a row of its own.
#[derive(Default)]
struct Limit {
    runs: AtomicUsize,
    /// Never ends after it has counted, once it has said so.
    halts: bool,
    reached: Notify,
    proof: Option<(ProofClass, Digest)>,
}

impl FirstPart<DbStore, PostRequest> for Limit {
    fn proof(&self) -> Option<(ProofClass, Digest)> {
        self.proof
    }

    async fn run(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        _: &PostRequest,
    ) -> Result<(), FirstStop> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        if tx.optional::<counted::Take>(()).await?.is_none() {
            return Err(FirstStop::Refused(b"limit".to_vec()));
        }
        if self.halts {
            self.reached.notify_one();
            pending::<()>().await;
        }
        Ok(())
    }

    fn refusal(&self, kept: &[u8]) -> Refused {
        assert_eq!(kept, b"limit");
        GeneralError::NotAllowed.into()
    }
}

/// Two wallets with money and a counter that takes this many.
async fn counted_world(most: i64) -> (Arc<World>, ProviderPlace, ProviderPlace) {
    let world = World::new().await;
    let (first, second, bank) = funded(&world).await;
    let (first, second) = (ProviderPlace::Wallet(first), ProviderPlace::Wallet(second));
    for (nth, to) in [(1, first.clone()), (2, second.clone())] {
        post(&world, nth, transfer(&world, bank.clone(), to, 100)).await;
    }
    let _ = world.db.ask(&format!(
        "CREATE TABLE wallet.test_counter (used bigint NOT NULL, most bigint NOT NULL);
         INSERT INTO wallet.test_counter VALUES (0, {most});
         GRANT SELECT, UPDATE ON wallet.test_counter TO wallet_write;"
    ));
    (Arc::new(world), first, second)
}

async fn limited(
    world: &World,
    nth: u32,
    request: PostRequest,
    limit: &Limit,
) -> Result<ProviderPosting, Halt<WalletError>> {
    let admitted = handed_on::<op::Post>(None, key(nth));
    provider(world)
        .post_after(&mut world.context(), &admitted, request, limit, &())
        .await
}

fn code_of(outcome: Result<ProviderPosting, Halt<WalletError>>) -> String {
    let Err(Halt::Passed(refused)) = outcome else {
        panic!("not refused");
    };
    refused.failure.code().to_string()
}

/// What is counted, and the journals.
fn state(world: &World) -> String {
    world.db.ask(
        "SELECT (SELECT used FROM wallet.test_counter) || ' ' ||
             (SELECT count(*) FROM ledger.journal)",
    )
}

// Verifies: WAL-023.
#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_the_first_part_leaves_nothing_and_is_said_again() {
    let (world, first, second) = counted_world(0).await;
    let request = transfer(&world, first, second, 10);
    let (limit, before) = (Limit::default(), state(&world));
    let refused = code_of(limited(&world, 3, request.clone(), &limit).await);
    assert_eq!(refused, "WLT-0005");
    assert_eq!(code_of(limited(&world, 3, request, &limit).await), refused);
    assert_eq!(limit.runs.load(Ordering::SeqCst), 1);
    assert_eq!(state(&world), before);
    let kept = became(&world, 3).await;
    assert_eq!(kept, Ok(ProviderResult::Refused(code("WLT-0005"))));
}

// Verifies: WAL-023.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_booking_takes_the_first_part_back_and_a_repeat_runs_it_once() {
    let (world, first, second) = counted_world(5).await;
    let (limit, before) = (Limit::default(), state(&world));
    let too_much = transfer(&world, first.clone(), second.clone(), 1_000);
    assert!(limited(&world, 3, too_much, &limit).await.is_err());
    assert_eq!(state(&world), before);
    let request = transfer(&world, first, second, 10);
    let booked = limited(&world, 4, request.clone(), &limit).await.unwrap();
    let again = limited(&world, 4, request, &limit).await.unwrap();
    assert_eq!(booked, again);
    assert_eq!(limit.runs.load(Ordering::SeqCst), 2);
    assert!(state(&world).starts_with("1 "));
}

// Verifies: WAL-023.
#[tokio::test(flavor = "multi_thread")]
async fn opposite_postings_with_one_counter_neither_block_nor_pass_it() {
    let (world, first, second) = counted_world(3).await;
    let limit = Arc::new(Limit::default());
    let mut all = JoinSet::new();
    for nth in 0..8 {
        let (from, to) = if nth % 2 == 0 {
            (first.clone(), second.clone())
        } else {
            (second.clone(), first.clone())
        };
        let (world, limit) = (world.clone(), limit.clone());
        let request = transfer(&world, from, to, 1);
        all.spawn(async move { limited(&world, 10 + nth, request, &limit).await });
    }
    let (booked, refused): (Vec<_>, Vec<_>) =
        all.join_all().await.into_iter().partition(Result::is_ok);
    assert_eq!((booked.len(), refused.len()), (3, 5));
    for one in refused {
        assert_eq!(code_of(one), "WLT-0005");
    }
    assert!(state(&world).starts_with("3 "));
}

// Verifies: WAL-023.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_after_the_first_part_leaves_nothing_and_it_holds_no_wallet() {
    let (world, first, second) = counted_world(5).await;
    let limit = Limit {
        halts: true,
        ..Limit::default()
    };
    let request = transfer(&world, first.clone(), second.clone(), 10);
    let before = state(&world);
    tokio::select! {
        _ = limited(&world, 3, request.clone(), &limit) => panic!("it has ended"),
        () = async {
            limit.reached.notified().await;
            // No wallet and no account is locked yet: others book on both.
            post(&world, 4, transfer(&world, first, second, 1)).await;
        } => {}
    }
    let after = state(&world);
    assert!(after.starts_with("0 "));
    assert_ne!(after, before);
    let goes = Limit::default();
    assert!(limited(&world, 3, request, &goes).await.is_ok());
    assert!(state(&world).starts_with("1 "));
}

/// The proofs in the causes of the journals, the oldest first.
fn proofs(world: &World) -> String {
    world.db.ask(
        "SELECT string_agg(coalesce(c.proof_class || ':' || encode(c.proof_hash, 'hex'), '-'), ' '
             ORDER BY j.posted_at, j.id) FROM ledger.journal AS j
         JOIN kit.causes AS c ON c.id = j.cause_id WHERE c.op = 'wallet.Post'",
    )
}

// Verifies: MOV-110, WAL-023 (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_proof_of_the_first_part_stands_in_the_history_of_the_booking() {
    let (world, first, second) = counted_world(1).await;
    let limit = Limit {
        proof: Some((ProofClass::Person, Digest::new([0xab; 32]))),
        ..Limit::default()
    };
    let request = transfer(&world, first.clone(), second.clone(), 10);
    assert!(limited(&world, 3, request, &limit).await.is_ok());
    let wanted = format!("- - person:{}", "ab".repeat(32));
    assert_eq!(proofs(&world).trim(), wanted);
    // A proof does not help what the first part refuses: nothing is booked, and nothing
    // carries the proof.
    let refused = transfer(&world, first, second, 10);
    let before = state(&world);
    let code = code_of(limited(&world, 4, refused.clone(), &limit).await);
    assert_eq!(code, "WLT-0005");
    assert_eq!(code_of(limited(&world, 4, refused, &limit).await), code);
    assert_eq!(state(&world), before);
    assert_eq!(proofs(&world).trim(), wanted);
}
