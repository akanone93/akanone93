// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The business day: closing, export, the moment of the turn and the work by itself.

use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use kit_jobs::{Step, Tasks};
use ledger::LedgerDayState::{Closed, Closing, Open};
use ledger::{Duty, LedgerDay, LedgerOrder, LedgerProofResult, ListDaysRequest};

use crate::keys::{TestKey, TestWatch};
use crate::world::{World, date, refusal};

impl World {
    pub(crate) async fn close_due(&self) -> Vec<String> {
        let mut context = self.context();
        let left = self.ledger.close_days(&mut context, Duration::ZERO).await;
        left.unwrap().iter().map(ToString::to_string).collect()
    }

    async fn day(&self, day: &str) -> LedgerDay {
        let read = self
            .context()
            .read(async |rx| self.ledger.get_day(rx, date(day)).await)
            .await;
        read.unwrap()
    }

    pub(crate) async fn export(
        &self,
        day: &str,
    ) -> Result<ledger::ExportDayResponse, ledger::Fault> {
        self.context()
            .read(async |rx| self.ledger.export_day(rx, date(day)).await)
            .await
    }
}

// Verifies: LED-083, LED-084, LED-085.
#[tokio::test(flavor = "multi_thread")]
async fn closing_stores_the_day_and_the_export_is_always_the_same() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(900).await;
    assert_eq!(world.day("2026-03-10").await.journals, 1);
    assert!(refusal(world.export("2026-03-10").await).contains("business_date"));
    assert!(refusal(world.export("2026-03-09").await).contains("NotFound"));
    world.turn("2026-03-11").await;
    assert_eq!(world.close_due().await, Vec::<String>::new());
    let day = world.day("2026-03-10").await;
    assert_eq!((day.state, day.journals), (Closed, 1));
    assert_eq!(day.proof_result, Some(LedgerProofResult::Succeeded));
    let totals: Vec<_> = day
        .totals
        .iter()
        .map(|t| {
            (
                t.code.as_str(),
                t.debit.minor_units(),
                t.credit.minor_units(),
            )
        })
        .collect();
    assert_eq!(totals, [("1000", 900, 0), ("2000", 0, 900)]);
    let first = world.export("2026-03-10").await.unwrap();
    let mut late = world.transfer("late", wallet, bank, 1);
    late.business_date = Some(date("2026-03-10"));
    assert!(refusal(world.post(&late).await).contains("DAY"));
    late.business_date = None;
    late.value_date = Some(date("2026-03-10"));
    world.post(&late).await.unwrap();
    assert_eq!(world.export("2026-03-10").await.unwrap(), first);
    assert_eq!(world.db.ask("SELECT count(*) FROM ledger.day_balance"), "2");
    assert_eq!(world.events("dayClosed"), "1");
    assert_eq!(world.close_due().await, Vec::<String>::new());
    assert_eq!(world.events("dayClosed"), "1");
}

// Verifies: LED-080, LED-081.
#[tokio::test(flavor = "multi_thread")]
async fn a_posting_at_the_turn_belongs_to_exactly_one_day() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(10_000).await;
    let posts = async |group: u8| {
        for n in 0..15 {
            let key = format!("turn/{group}/{n}");
            world
                .post(&world.transfer(&key, wallet, bank, 1))
                .await
                .unwrap();
        }
    };
    tokio::join!(posts(1), posts(2), posts(3), world.turn("2026-03-11"));
    assert_eq!(world.close_due().await, Vec::<String>::new());
    let (old, new) = (world.day("2026-03-10").await, world.day("2026-03-11").await);
    assert_eq!((old.state, new.state), (Closed, Open));
    assert_eq!(old.journals + new.journals, 46);
    let proof = world.prove(ledger::LedgerProofKind::Full).await;
    assert_eq!(proof.result, LedgerProofResult::Succeeded);
    let wrong = world.db.ask(
        "SELECT count(*) FROM ledger.line AS l JOIN ledger.journal AS j ON j.id = l.journal_id
         WHERE j.business_date <> l.business_date",
    );
    assert_eq!(wrong, "0");
}

/// The dates of all days, read in pages of three.
async fn all_days(world: &World) -> Vec<String> {
    let mut request = ListDaysRequest {
        from_date: None,
        to_date: None,
        page_size: Some(3),
        page_token: None,
        order_by: Some(LedgerOrder::OldestFirst),
    };
    let mut seen = Vec::new();
    loop {
        let page = world
            .context()
            .read(async |rx| world.ledger.list_days(rx, &request).await)
            .await
            .unwrap();
        seen.extend(page.days.iter().map(|d| d.business_date.to_string()));
        let Some(next) = page.next_page_token else {
            break;
        };
        request.page_token = Some(next);
    }
    seen
}

// Verifies: LED-082, LED-086.
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupted_closing_goes_on_and_two_at_once_are_one() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(50).await;
    world.seal().await.unwrap();
    world.turn("2026-03-13").await;
    let key = Arc::new(TestKey::new("chain-1"));
    key.down.store(true, Ordering::SeqCst);
    let ledger = world.ledger.clone().with_chain_key(key);
    let mut context = world.context();
    assert!(
        ledger
            .close_days(&mut context, Duration::ZERO)
            .await
            .is_err()
    );
    assert_eq!(world.day("2026-03-10").await.state, Closing);
    // The next try takes the waiting proof up again instead of starting another one.
    assert!(
        ledger
            .close_days(&mut context, Duration::ZERO)
            .await
            .is_err()
    );
    assert_eq!(world.db.ask("SELECT count(*) FROM ledger.proof"), "1");
    world
        .post(&world.transfer("on", wallet, bank, 1))
        .await
        .unwrap();
    let (first, second) = tokio::join!(world.close_due(), world.close_due());
    // Whoever lost the race may name a day that the other one closed.
    assert!(first.len() + second.len() <= 3);
    assert_eq!(world.close_due().await, Vec::<String>::new());
    for day in ["2026-03-10", "2026-03-11", "2026-03-12"] {
        assert_eq!(world.day(day).await.state, Closed, "{day}");
    }
    assert_eq!(world.events("dayClosed"), "3");

    let seen = all_days(&world).await;
    assert_eq!(
        seen,
        ["2026-03-10", "2026-03-11", "2026-03-12", "2026-03-13"]
    );
}

// Verifies: LED-063, LED-082.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_proof_keeps_the_day_closing_and_the_next_one_goes_on() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(50).await;
    world.tamper("UPDATE ledger.balance SET held = 1 WHERE booked_credit > 0");
    world.turn("2026-03-11").await;
    assert_eq!(world.close_due().await, ["2026-03-10"]);
    let day = world.day("2026-03-10").await;
    assert_eq!(
        (day.state, day.proof_result),
        (Closing, Some(LedgerProofResult::Failed))
    );
    assert_eq!(world.events("dayClosed"), "0");
    let other = world.account("2000").await;
    world
        .post(&world.transfer("goes-on", bank, other, 1))
        .await
        .unwrap();
    assert_eq!(world.status(wallet), "blocked");
    // Within the interval the failed day is left alone.
    let mut context = world.context();
    let left = world
        .ledger
        .close_days(&mut context, Duration::from_secs(300))
        .await;
    assert_eq!(left.unwrap(), Vec::new());
    assert_eq!(world.db.ask("SELECT count(*) FROM ledger.proof"), "1");
}

// Verifies: LED-062, LED-070, LED-072, LED-081.
#[tokio::test(flavor = "multi_thread")]
async fn the_ledger_does_its_work_by_itself() {
    let world = World::new().await;
    world.funded(50).await;
    let watch = Arc::new(TestWatch::default());
    let mut context = world.context();
    for duty in Duty::ALL {
        let alarm = |alarm| panic!("{duty:?}: {alarm:?}");
        let step = world.ledger.step(duty, &mut context, &*watch, &alarm).await;
        let busy = matches!(duty, Duty::TurnDay | Duty::Seal);
        let wanted = if busy { Step::Busy } else { Step::Idle };
        assert_eq!(step.unwrap(), wanted, "{duty:?}");
    }
    assert_eq!(watch.seen.lock().unwrap().len(), 1);
    assert_eq!(world.db.ask("SELECT count(*) FROM ledger.block"), "1");
    let waiting = "SELECT count(*) FROM ledger.proof WHERE kind = 'partial' AND result = 'running'";
    assert_eq!(world.db.ask(waiting), "1");

    let tasks = Tasks::new();
    let stopping = tasks.stopping();
    let kept = world.ledger.clone().keep(
        Duty::RunProofs,
        stopping,
        || world.context(),
        &*watch,
        |alarm| panic!("{alarm:?}"),
    );
    let stop = async {
        for _ in 0..100 {
            if world.db.ask(waiting) == "0" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        tasks.end(Duration::from_secs(5)).await;
    };
    tokio::join!(kept, stop);
    assert_eq!(world.db.ask(waiting), "0");
}
