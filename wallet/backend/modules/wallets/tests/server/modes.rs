// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The same checks against both modes of `WalletProvider`, the choice by `wallet.mode`, and
//! the restrictions that the provider states.

use core::future::{Future, ready};
use core::sync::atomic::{AtomicUsize, Ordering};

use kit_contract::{CommitWith, DbStore, Store, UuidText, Wire};
use kit_errors::Failure;
use kit_ids::{BusinessDate, Instant, LedgerAccountId, MovementId, WalletId};
use ledger::LedgerSide;
use wallets::provider::{
    CaptureHoldRequest, GetPostingRequest, PlaceHoldRequest, PostRequest, ProviderAccount,
    ProviderHoldFor, ProviderLine, ProviderPlace, ProviderRelease, ProviderResult,
    ReleaseHoldRequest, WalletProvider, op,
};
use wallets::{ModalProvider, NativeProvider, WalletHoldReason, WalletMode, WalletRestrictionSide};

use crate::connected::{Stage, account, stage};
use crate::provider::handed_on;
use crate::world::{World, code, key, money};

/// Counts how often the changes of the caller became final.
#[derive(Default)]
struct Count(AtomicUsize);

impl<A> CommitWith<DbStore, A> for Count {
    fn commit(
        &self,
        _: &mut <DbStore as Store>::Transaction<'_>,
        _: &A,
    ) -> impl Future<Output = Result<(), Failure>> + Send {
        self.0.fetch_add(1, Ordering::SeqCst);
        ready(Ok(()))
    }
}

fn hold(movement: MovementId, wallet: WalletId, units: i64) -> PlaceHoldRequest {
    PlaceHoldRequest {
        wallet_id: wallet,
        amount: money(units),
        reason_code: WalletHoldReason::Payment,
        expires_at: Instant::parse("2027-01-01T00:00:00.000Z").unwrap(),
        held_for: ProviderHoldFor::Movement(movement),
        approved_by: Vec::new(),
        hold_id: None,
    }
}

fn to(wallet: WalletId, side: LedgerSide, units: i64) -> ProviderLine {
    ProviderLine {
        place: ProviderPlace::Wallet(wallet),
        side,
        amount: money(units),
    }
}

/// What every mode does with a payer that has money and a receiver.
async fn suite(world: &World, provider: &ModalProvider, payer: WalletId, receiver: WalletId) {
    let count = Count::default();
    let mut context = world.context();
    let ctx = &mut context;
    let before = world_balance(provider, world, payer).await;
    let movement = world.movement();
    let asked = hold(movement, payer, 103);
    let placed = handed_on::<op::PlaceHold>(None, key(101));
    let first = provider.place_hold(ctx, &placed, asked.clone(), &count);
    let first = first.await.unwrap();
    assert_eq!(first.available, money(before - 103));
    let again = provider.place_hold(ctx, &placed, asked, &count).await;
    assert_eq!(again.unwrap().hold_id, first.hold_id);
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
    let fees = ProviderLine {
        place: ProviderPlace::Account(ProviderAccount {
            account_code: code("4000"),
            owner_ref: None,
        }),
        side: LedgerSide::Credit,
        amount: money(3),
    };
    let capture = CaptureHoldRequest {
        hold_id: first.hold_id,
        movement_id: movement,
        r#type: code("transfer"),
        lines: vec![
            to(payer, LedgerSide::Debit, 103),
            to(receiver, LedgerSide::Credit, 100),
            fees,
        ],
        release_rest: true,
    };
    let captured = handed_on::<op::CaptureHold>(None, key(102));
    let one = provider.capture_hold(ctx, &captured, capture.clone(), &count);
    let one = one.await.unwrap();
    let two = provider.capture_hold(ctx, &captured, capture, &count).await;
    assert_eq!(two.unwrap().posting_id, one.posting_id);
    assert_eq!(count.0.load(Ordering::SeqCst), 2);

    let asked = hold(world.movement(), payer, 50);
    let placed = handed_on::<op::PlaceHold>(None, key(103));
    let held = provider.place_hold(ctx, &placed, asked, &count).await;
    let release = ReleaseHoldRequest {
        hold_id: held.unwrap().hold_id,
        part: ProviderRelease::All(true),
    };
    let released = handed_on::<op::ReleaseHold>(None, key(104));
    let back = provider.release_hold(ctx, &released, release, &count).await;
    assert_eq!(back.unwrap().available, money(before - 103));

    let post = PostRequest {
        movement_id: world.movement(),
        r#type: code("transfer"),
        lines: vec![
            to(payer, LedgerSide::Debit, 7),
            to(receiver, LedgerSide::Credit, 7),
        ],
        value_date: BusinessDate::parse("2026-03-10").unwrap(),
        approved_by: Vec::new(),
    };
    let posted = handed_on::<op::Post>(None, key(105));
    let one = provider.post(ctx, &posted, post.clone(), &count).await;
    let two = provider.post(ctx, &posted, post, &count).await;
    assert_eq!(one.unwrap().posting_id, two.unwrap().posting_id);
    assert_eq!(world_balance(provider, world, payer).await, before - 110);

    let enquiry = handed_on::<op::GetPosting>(None, key(106));
    for (asked, held) in [(key(101), true), (key(999), false)] {
        let request = GetPostingRequest { key: asked };
        let answer = provider.get_posting(ctx, &enquiry, request).await.unwrap();
        match answer.result {
            ProviderResult::Held(_) => assert!(held),
            ProviderResult::NotKnown(true) => assert!(!held),
            other => panic!("{}", other.write()),
        }
    }
}

async fn world_balance(provider: &ModalProvider, world: &World, wallet: WalletId) -> i64 {
    let asked = handed_on::<op::GetBalance>(None, UuidText::parse(key(7).as_str()).unwrap());
    let request = wallets::provider::ProviderBalanceRequest { wallet_id: wallet };
    let mut context = world.context();
    let balance = provider.get_balance(&mut context, &asked, request).await;
    balance.unwrap().available.minor_units()
}

fn modal(world: &World, s: &Stage, mode: WalletMode) -> ModalProvider {
    let native = NativeProvider::new(world.wallets.clone(), world.database.clone());
    ModalProvider::new(mode, native, s.connected.clone(), world.database.clone())
}

// Verifies: WAL-020.
#[tokio::test(flavor = "multi_thread")]
async fn connected_mode_passes_the_checks_of_the_provider() {
    let s = stage().await;
    let provider = modal(&s.world, &s, WalletMode::Connected);
    suite(&s.world, &provider, s.payer, s.receivers[0]).await;
}

// Verifies: WAL-020.
#[tokio::test(flavor = "multi_thread")]
async fn native_mode_passes_the_same_checks() {
    let s = stage().await;
    let world = World::new().await;
    account(&world, "4000", None).await;
    let mut ids: Vec<LedgerAccountId> = Vec::new();
    let mut wallets = Vec::new();
    for nth in 1..=2 {
        let opening = world.main(nth, world.party());
        wallets.push(world.open(&opening).await.unwrap().wallet_id);
    }
    ids.push(world.bank().await);
    let from = wallets::Place::Account(ids[0]);
    let paid = wallets::Place::Wallet(wallets[0]);
    world.pay("fund", from, paid, 1_000, &[]).await.unwrap();
    let provider = modal(&world, &s, WalletMode::Native);
    suite(&world, &provider, wallets[0], wallets[1]).await;
}

// Verifies: WAL-020.
#[tokio::test(flavor = "multi_thread")]
async fn a_wallet_of_the_other_mode_and_an_unknown_mode_are_refused() {
    assert!(WalletMode::parse("both").is_err());
    let s = stage().await;
    let connected = modal(&s.world, &s, WalletMode::Connected);
    let native = modal(&s.world, &s, WalletMode::Native);
    let count = Count::default();
    let mut context = s.world.context();
    let ctx = &mut context;
    let asked = hold(s.world.movement(), s.payer, 5);
    let placed = handed_on::<op::PlaceHold>(None, key(201));
    let held = connected.place_hold(ctx, &placed, asked.clone(), &count);
    let held = held.await.unwrap().hold_id;
    // The mode has changed while the hold stands.
    let other = handed_on::<op::PlaceHold>(None, key(202));
    assert!(native.place_hold(ctx, &other, asked, &count).await.is_err());
    let release = ReleaseHoldRequest {
        hold_id: held,
        part: ProviderRelease::All(true),
    };
    let released = handed_on::<op::ReleaseHold>(None, key(203));
    let refused = native.release_hold(ctx, &released, release, &count).await;
    assert!(refused.is_err());
    assert_eq!(s.bank.0.lock().unwrap().holds.len(), 1);
}

// Verifies: WAL-030, WAL-032.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_provider_blocks_is_blocked_until_it_signs_that_it_lifted_it() {
    let s = stage().await;
    let mut context = s.world.context();
    let restrictions = || {
        let sql = "SELECT count(*) FROM wallet.restriction WHERE source = 'provider' \
            AND state = 'active'";
        s.world.db.ask(sql).trim().to_owned()
    };
    let say = |blocked, lifted: Option<String>| {
        let mut books = s.bank.0.lock().unwrap();
        books.blocked = blocked;
        books.lifted = lifted.map(String::into_bytes);
    };
    say(Some(WalletRestrictionSide::Outgoing), None);
    for _ in 0..2 {
        let read = s.connected.balance(&mut context, s.payer).await;
        read.unwrap();
    }
    assert_eq!(restrictions(), "1");
    // Silence and a statement for another wallet lift nothing.
    for lifted in [None, Some(format!("lifted {}", s.receivers[0]))] {
        say(None, lifted);
        let transfer = s.transfer(1);
        let refused = s.connected.transfer(&mut context, &transfer).await;
        assert!(refused.is_err(), "{refused:?}");
        assert_eq!(restrictions(), "1");
    }
    say(None, Some(format!("lifted {}", s.payer)));
    let transfer = s.transfer(1);
    s.connected.transfer(&mut context, &transfer).await.unwrap();
    assert_eq!(restrictions(), "0");
}
