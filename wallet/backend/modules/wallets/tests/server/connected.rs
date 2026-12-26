// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Connected mode against a stand-in for the bank's system, the guard and the movement: lost
//! answers, wrong statements, refusals and a stop at every boundary.

use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::Poll;
use core::time::Duration;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use kit_db::Cause;
use kit_flow::Boundaries;
use kit_ids::{LedgerAccountId, MovementId, WalletId};
use ledger::{LedgerAccountPolicy, OpenAccountRequest};
use wallets::{Connected, ConnectedAccounts, ConnectedReversal, ConnectedTransfer, Progress};

use crate::bank::{Bank, Fail, Guard, Lie, Movements, StopAt, at};
use crate::world::{World, code, money};

pub(crate) struct Stage {
    pub(crate) world: World,
    pub(crate) bank: Arc<Bank>,
    pub(crate) guard: Arc<Guard>,
    pub(crate) movements: Arc<Movements>,
    pub(crate) connected: Connected,
    pub(crate) payer: WalletId,
    pub(crate) receivers: Vec<WalletId>,
    pub(crate) fees: LedgerAccountId,
}

pub(crate) async fn account(
    world: &World,
    number: &str,
    policy: Option<LedgerAccountPolicy>,
) -> LedgerAccountId {
    let request = OpenAccountRequest {
        code: code(number),
        currency: money(0).currency(),
        owner_ref: None,
        policy,
        overdraft_limit: None,
        busy: false,
    };
    world
        .context()
        .transaction(Cause::operation("ledger.OpenAccount"), async |tx| {
            world.ledger.open_account(tx, &request).await
        })
        .await
        .unwrap()
        .account
        .id
}

pub(crate) async fn stage() -> Stage {
    let world = World::new().await;
    let accounts = ConnectedAccounts {
        collecting_ref: "collecting".to_owned(),
        mirror: account(&world, "2000", Some(LedgerAccountPolicy::Unbounded)).await,
        unsettled: account(&world, "2900", None).await,
    };
    let fees = account(&world, "4000", None).await;
    let bank = Arc::new(Bank::default());
    let guard = Arc::new(Guard::default());
    let movements = Arc::new(Movements::default());
    let connected = Connected::new(
        world.wallets.clone(),
        bank.clone(),
        guard.clone(),
        movements.clone(),
        accounts,
    );
    let mut wallets = Vec::new();
    for nth in 1..=4 {
        let opening = world.main(nth, world.party());
        let wallet = world.open(&opening).await.unwrap().wallet_id;
        let mut context = world.context();
        assert!(connected.open(&mut context, wallet).await.unwrap());
        assert!(connected.open(&mut context, wallet).await.unwrap());
        wallets.push(wallet);
    }
    let payer = wallets.remove(0);
    bank.0
        .lock()
        .unwrap()
        .wallets
        .insert(payer.to_string(), 1_000_000);
    Stage {
        world,
        bank,
        guard,
        movements,
        connected,
        payer,
        receivers: wallets,
        fees,
    }
}

impl Stage {
    pub(crate) fn transfer(&self, receivers: usize) -> ConnectedTransfer {
        let each = self.receivers.iter().take(receivers);
        ConnectedTransfer {
            movement: self.world.movement(),
            kind: code("transfer"),
            payer: self.payer,
            receivers: each.map(|w| (*w, money(100))).collect(),
            others: vec![(self.fees, money(3))],
            outside: false,
            expires_at: at("2026-03-10T10:00:00.000Z"),
            approved_by: Vec::new(),
        }
    }

    async fn run(&self, transfer: &ConnectedTransfer) -> Progress {
        let mut context = self.world.context();
        self.connected
            .transfer(&mut context, transfer)
            .await
            .unwrap()
    }

    fn fail(&self, at: &'static str, how: Fail) {
        self.bank.0.lock().unwrap().fail.insert(at, how);
    }

    fn count(&self, what: &str) -> usize {
        let books = self.bank.0.lock().unwrap();
        books.done.iter().filter(|k| **k == what).count()
    }

    fn units(&self, wallet: WalletId) -> i64 {
        let books = self.bank.0.lock().unwrap();
        books.balance(&wallet.to_string()).booked.minor_units()
    }

    fn journals(&self, movement: MovementId) -> String {
        let sql = format!(
            "SELECT count(*) FROM ledger.journal WHERE source_key = 'connected:{movement}'"
        );
        self.world.db.ask(&sql).trim().to_owned()
    }
}

// Verifies: WAL-024, WAL-029.
// Example: WAL-024/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_answer_at_each_call_is_asked_for_and_never_sent_under_a_new_key() {
    let s = stage().await;
    for (call, receivers) in [("hold", 1), ("capture", 1), ("post", 2)] {
        for how in [Fail::LostAnswer, Fail::LostRequest] {
            let transfer = s.transfer(receivers);
            let before = (s.count("hold"), s.count("capture"), s.count("post"));
            s.fail(call, how);
            assert_eq!(
                s.run(&transfer).await,
                Progress::InProgress,
                "{call} {how:?}"
            );
            assert_eq!(
                s.run(&transfer).await,
                Progress::Completed,
                "{call} {how:?}"
            );
            assert_eq!(s.run(&transfer).await, Progress::Completed);
            let posts = if receivers > 1 { receivers } else { 0 };
            assert_eq!(s.count("hold") - before.0, 1);
            assert_eq!(s.count("capture") - before.1, 1);
            assert_eq!(s.count("post") - before.2, posts);
            assert_eq!(s.journals(transfer.movement), "1");
        }
    }
    let mut other = s.transfer(1);
    s.run(&other).await;
    other.others = vec![(s.fees, money(4))];
    let mut context = s.world.context();
    assert!(s.connected.transfer(&mut context, &other).await.is_err());
}

// Verifies: WAL-025.
// Example: WAL-025/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_hold_without_a_fitting_statement_is_released_and_nothing_is_posted() {
    let s = stage().await;
    for lie in [
        Lie::Account,
        Lie::Amount,
        Lie::Movement,
        Lie::End,
        Lie::Missing,
    ] {
        s.bank.0.lock().unwrap().lie = Some(lie);
        let transfer = s.transfer(1);
        let failed = Progress::Failed("WLT-1060".to_owned());
        assert_eq!(s.run(&transfer).await, failed);
        assert_eq!(s.run(&transfer).await, failed);
        assert!(s.bank.0.lock().unwrap().holds.is_empty());
        assert_eq!(s.journals(transfer.movement), "0");
    }
    assert_eq!(s.count("capture"), 0);
    assert_eq!(s.movements.exceptions.lock().unwrap().len(), 5);
}

// Verifies: WAL-022, WAL-023, WAL-027.
// Example: WAL-022/a.
#[tokio::test(flavor = "multi_thread")]
async fn stale_values_are_marked_and_never_decide_and_other_channels_are_found() {
    let s = stage().await;
    let payer = s.payer;
    let mut context = s.world.context();
    let live = s.connected.balance(&mut context, payer).await.unwrap();
    assert_eq!(
        (live.available.minor_units(), live.stale),
        (1_000_000, false)
    );
    s.bank
        .0
        .lock()
        .unwrap()
        .wallets
        .insert(payer.to_string(), 5);
    s.world.heard.0.lock().unwrap().clear();
    s.world.clock.set(at("2026-03-10T09:01:01.000Z"));
    let sync = Duration::from_secs(60);
    assert_eq!(s.connected.watch(&mut context, sync).await.unwrap(), 1);
    assert_eq!(s.world.heard.0.lock().unwrap().len(), 1);
    s.bank.0.lock().unwrap().silent = true;
    let old = s.connected.balance(&mut context, payer).await.unwrap();
    assert_eq!((old.available.minor_units(), old.stale), (5, true));
    let transfer = s.transfer(1);
    let refused = s.connected.transfer(&mut context, &transfer).await;
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(s.count("hold"), 0);
}

// Verifies: WAL-028.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_guard_refuses_is_posted_nowhere() {
    let s = stage().await;
    s.guard.0.lock().unwrap().insert(3);
    let transfer = s.transfer(1);
    let failed = Progress::Failed("WLT-0005".to_owned());
    assert_eq!(s.run(&transfer).await, failed);
    assert_eq!(s.run(&transfer).await, failed);
    let reversal = ConnectedReversal {
        movement: s.world.movement(),
        kind: code("refund"),
        of_key: "earlier".to_owned(),
        from: s.receivers[0],
        to: s.payer,
        amount: money(100),
    };
    let mut context = s.world.context();
    let refused = s.connected.reverse(&mut context, &reversal).await.unwrap();
    assert_eq!(refused, failed);
    assert_eq!(s.count("capture") + s.count("reverse"), 0);
    assert_eq!(s.journals(transfer.movement), "0");
    assert_eq!(s.journals(reversal.movement), "0");
    s.guard.0.lock().unwrap().clear();
    let mut again = reversal.clone();
    again.movement = s.world.movement();
    let done = s.connected.reverse(&mut context, &again).await.unwrap();
    assert_eq!(done, Progress::Completed);
    let repeat = s.connected.reverse(&mut context, &again).await.unwrap();
    assert_eq!((repeat, s.count("reverse")), (Progress::Completed, 1));
}

// Verifies: WAL-029.
// Example: WAL-029/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_receiver_leaves_its_part_aside_and_the_others_are_paid() {
    let s = stage().await;
    // The posting to the second receiver is refused.
    s.guard.0.lock().unwrap().insert(11);
    let transfer = s.transfer(3);
    assert_eq!(s.run(&transfer).await, Progress::Completed);
    assert_eq!(s.run(&transfer).await, Progress::Completed);
    let got: Vec<i64> = s.receivers.iter().map(|w| s.units(*w)).collect();
    assert_eq!(got, [100, 0, 100]);
    assert_eq!(s.units(s.payer), 1_000_000 - 303);
    assert_eq!(s.movements.exceptions.lock().unwrap().len(), 1);
    let unsettled = "SELECT sum(l.amount) FROM ledger.line AS l JOIN ledger.account AS a \
        ON a.id = l.account_id WHERE a.code = '2900'";
    assert_eq!(s.world.db.ask(unsettled).trim(), "100");
    // A capture that the provider refuses keeps the hold and never ends the movement.
    s.fail("capture", Fail::Refuse);
    let stuck = s.transfer(1);
    assert_eq!(s.run(&stuck).await, Progress::InProgress);
    assert_eq!(s.run(&stuck).await, Progress::InProgress);
    assert_eq!(s.bank.0.lock().unwrap().holds.len(), 1);
    let sql = format!(
        "SELECT wallet.run_end('{}', 'completed', NULL)",
        uuid(stuck.movement)
    );
    assert_eq!(
        s.world.as_module(&sql).unwrap().trim().lines().last(),
        Some("open")
    );
    for statement in [
        "UPDATE wallet.posting_step SET state = 'done'",
        "DELETE FROM wallet.remote_hold",
    ] {
        assert!(s.world.as_module(statement).is_err(), "{statement}");
    }
}

fn uuid(movement: MovementId) -> String {
    format!("{:032x}", u128::from_be_bytes(movement.to_bytes()))
}

/// Whether the run was stopped by a panic.
async fn stops_in<F: Future>(run: F) -> bool {
    let mut run = pin!(run);
    poll_fn(
        |context| match catch_unwind(AssertUnwindSafe(|| run.as_mut().poll(context))) {
            Ok(Poll::Ready(_)) => Poll::Ready(false),
            Ok(Poll::Pending) => Poll::Pending,
            Err(_) => Poll::Ready(true),
        },
    )
    .await
}

// Verifies: WAL-026.
#[tokio::test(flavor = "multi_thread")]
async fn a_hold_is_prolonged_or_its_movement_is_told_before_it_ends() {
    let s = stage().await;
    let mut context = s.world.context();
    let (margin, life) = (Duration::from_hours(2), Duration::from_hours(48));
    let mut open = Vec::new();
    for _ in 0..2 {
        s.fail("capture", Fail::LostRequest);
        let transfer = s.transfer(1);
        assert_eq!(s.run(&transfer).await, Progress::InProgress);
        open.push(transfer);
    }
    s.fail("prolong", Fail::Refuse);
    let done = s
        .connected
        .prolong(&mut context, margin, life)
        .await
        .unwrap();
    assert_eq!((done.prolonged, done.told), (1, 1));
    assert_eq!(s.movements.told.lock().unwrap().len(), 1);
    let again = s
        .connected
        .prolong(&mut context, margin, life)
        .await
        .unwrap();
    assert_eq!((again.prolonged, again.told), (1, 0));
    assert_eq!(s.bank.0.lock().unwrap().holds.len(), 2);
}

// Verifies: WAL-024, WAL-029.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_every_boundary_and_a_repeat_have_one_effect() {
    let s = stage().await;
    let mut stops = 0;
    for nth in 1.. {
        let mut transfer = s.transfer(2);
        transfer.outside = true;
        let before = (s.count("hold"), s.count("capture"), s.count("post"));
        let watch = Arc::new(StopAt(AtomicU32::new(nth)));
        let stopping = s
            .connected
            .clone()
            .with_boundaries(Boundaries::watched(watch));
        let mut context = s.world.context();
        let stopped = stops_in(stopping.transfer(&mut context, &transfer)).await;
        assert_eq!(s.run(&transfer).await, Progress::Completed, "stop {nth}");
        assert_eq!(s.count("hold") - before.0, 1, "stop {nth}");
        assert_eq!(s.count("capture") - before.1, 1, "stop {nth}");
        assert_eq!(s.count("post") - before.2, 2, "stop {nth}");
        assert_eq!(s.journals(transfer.movement), "1", "stop {nth}");
        if !stopped {
            break;
        }
        stops += 1;
    }
    assert!(stops > 20, "{stops}");
}
