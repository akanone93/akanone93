// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Random sequences of lines, cut-offs, payouts, lost and failed answers and returns. At the
//! end every line is in one batch, nothing is paid twice and no unit is lost.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_contract::{Caller, Code};
use kit_db::{Cause, Context};
use kit_testdb::TestDb;
use settlement::*;

use crate::Refused;
use crate::world::{World, admitted, agreement, line};

/// xorshift, so that a failing sequence is seen again from its number.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn amount(&mut self) -> i64 {
        i64::try_from(self.below(100_000)).unwrap() + 1
    }
}

static KEYS: AtomicU32 = AtomicU32::new(1000);

kit_db::queries! {
    module = "settlement", list = OF_THE_RUN;
    read Unfinished = "tests/queries/unfinished.sql": (&'a str,) -> (String, String);
    read Completed = "tests/queries/completed.sql": (&'a str,) -> (String, String, i64);
    read HeldReserve = "tests/queries/held_reserve.sql": (&'a str,) -> (i64);
}

struct Run {
    world: World,
    context: Context,
    dice: Dice,
    counterparty: String,
    party: String,
    account: String,
    seq: i64,
}

impl Run {
    async fn new(db: &Arc<TestDb>, number: u64) -> Self {
        let world = World::on(Arc::clone(db));
        let end = format!("{number:04}");
        let counterparty = format!("mer_01m8qedc00e00800000000{end}");
        let party = format!("pty_01jv000000e00800000000{end}");
        let account = format!("lac_01m8qedc00e00800000000{end}");
        let mut dice = Dice(number.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let share = if dice.below(2) == 0 { 0 } else { 100_000 };
        let mut agreed = agreement(i64::try_from(dice.below(2)).unwrap() * 20_000, share);
        agreed.agreement_id = format!("00000000-0000-4000-8000-00000001{end}");
        agreed.counterparty.clone_from(&counterparty);
        agreed.party_id.clone_from(&party);
        agreed.account_id.clone_from(&account);
        agreed.reserve_days = 0;
        let mut context = world.context();
        let stored = world.module.put_agreement(&mut context, &agreed).await;
        stored.unwrap().unwrap();
        Self {
            world,
            context,
            dice,
            counterparty,
            party,
            account,
            seq: 0,
        }
    }

    fn push(&mut self, kind: SettlementLineKind, net: i64, relates_to: Option<String>) {
        self.seq += 1;
        let line = Line {
            kind,
            relates_to,
            ..line(self.seq, net, 0, 0)
        };
        self.world.parts.state().lines.push(line);
    }

    fn lines(&mut self) {
        for _ in 0..=self.dice.below(3) {
            let amount = self.dice.amount();
            match self.dice.below(6) {
                0 => self.push(SettlementLineKind::Refund, -amount, Some("m".to_owned())),
                1 => self.push(SettlementLineKind::Fee, -amount / 2, None),
                _ => self.push(SettlementLineKind::Payment, amount, None),
            }
        }
    }

    async fn cut(&mut self) {
        self.roll_back().await;
        let module = &self.world.module;
        // A cut-off that cannot be made now changes nothing and is made later.
        let _ = module
            .cut_off(&mut self.context, &self.counterparty, "ETB")
            .await;
    }

    /// What a real ledger keeps after a transaction that did not end: only what is stored.
    async fn roll_back(&mut self) {
        let counterparty = self.counterparty.clone();
        let counterparty = counterparty.as_str();
        let held = self.context.read_boxed(move |tx| {
            Box::pin(async move { tx.optional::<HeldReserve>((counterparty,)).await })
        });
        let held: Result<_, kit_db::DbError> = held.await;
        self.world.parts.state().reserve = held.unwrap().map_or(0, |r| r.0);
    }

    async fn resume(&mut self) {
        let _ = self.world.module.resume(&mut self.context).await;
    }

    /// The batches that are neither open nor finished, with their states.
    async fn unfinished(&mut self) -> Vec<(String, String)> {
        let counterparty = self.counterparty.clone();
        let counterparty = counterparty.as_str();
        let rows = self.context.read_boxed(move |tx| {
            Box::pin(async move { tx.all::<Unfinished>((counterparty,)).await })
        });
        rows.await.map_err(|why: kit_db::DbError| why).unwrap()
    }

    async fn batch(&mut self, state: &str) -> Option<String> {
        let rows = self.unfinished().await;
        rows.into_iter().find(|r| r.0 == state).map(|r| r.1)
    }

    async fn approve(&mut self) {
        let Some(id) = self.batch("held").await else {
            return;
        };
        let request = ApproveBatchRequest {
            batch_ids: vec![kit_ids::SettlementBatchId::parse(&id).unwrap()],
            decision: SettlementBatchDecision::Release,
            reason_code: Code::parse("checked").unwrap(),
        };
        let key = KEYS.fetch_add(1, Ordering::SeqCst);
        let admitted = admitted::<op::ApproveBatch>(Caller::Staff, key);
        let module = self.world.module.clone();
        let done: Result<_, Refused> = self
            .context
            .transaction_boxed(Cause::operation("settlement.ApproveBatch"), |tx| {
                let (module, admitted, request) = (module.clone(), &admitted, request.clone());
                Box::pin(async move {
                    let done = module.approve_batch(tx, admitted, request).await;
                    done.map_err(|_| Refused::Operation)
                })
            })
            .await;
        drop(done);
    }

    /// The owner confirms an account: what has failed is tried again.
    async fn retry(&mut self) {
        if self.batch("failed").await.is_none() {
            return;
        }
        let request = SetPayoutAccountRequest {
            counterparty: Code::parse(&self.counterparty).unwrap(),
            party_id: kit_ids::PartyId::parse(&self.party).unwrap(),
            account_id: kit_ids::OutsideAccountId::parse("xac_01m8qedc00e008000000000001").unwrap(),
            confirmation: crate::rows::confirmation(),
        };
        let key = KEYS.fetch_add(1, Ordering::SeqCst);
        let call = admitted::<op::SetPayoutAccount>(Caller::System, key);
        let module = &self.world.module;
        let _ = module
            .set_payout_account(&mut self.context, &call, request)
            .await;
    }

    /// The bank sends one completed payout back, and the ledger shows the money again.
    async fn send_back(&mut self) {
        let _ = self.world.module.stop_at(0);
        let counterparty = self.counterparty.clone();
        let counterparty = counterparty.as_str();
        let found = self.context.read_boxed(move |tx| {
            Box::pin(async move { tx.optional::<Completed>((counterparty,)).await })
        });
        let found: Result<_, kit_db::DbError> = found.await;
        let Some((key, movement, amount)) = found.unwrap() else {
            return;
        };
        let back = Payment::Returned {
            movement_id: movement.clone(),
        };
        self.world.parts.state().payments.insert(key, back);
        let module = &self.world.module;
        module
            .payout_returned(&mut self.context, &movement)
            .await
            .unwrap();
        self.push(SettlementLineKind::Return, amount, Some(movement));
    }

    async fn step(&mut self) {
        match self.dice.below(12) {
            0 | 1 => self.lines(),
            2 | 3 => self.cut().await,
            4 => self.approve().await,
            5 => self.resume().await,
            6 => {
                let lose = self.dice.below(2) == 0;
                self.world.parts.state().lose_answer = lose;
            }
            7 => self.world.parts.state().fail_next = true,
            8 => self.send_back().await,
            9 => {
                let nth = u32::try_from(self.dice.below(12)).unwrap();
                let _ = self.world.module.stop_at(nth);
            }
            10 => self.retry().await,
            // A payout that certainly fails, and the next run of the job.
            _ => {
                self.world.parts.state().fail_next = true;
                self.approve().await;
                self.resume().await;
                self.resume().await;
            }
        }
    }

    async fn drain(&mut self) {
        let _ = self.world.module.stop_at(0);
        self.world.parts.state().lose_answer = false;
        self.world.parts.state().fail_next = false;
        for _ in 0..12 {
            self.cut().await;
            while self.batch("held").await.is_some() {
                self.approve().await;
            }
            self.retry().await;
            self.resume().await;
            if self.unfinished().await.is_empty() {
                return;
            }
        }
    }

    fn check(&self) {
        let c = &self.counterparty;
        let account = &self.account;
        let found = self.world.ask(&format!(
            "SELECT (SELECT count(*) || ' ' || coalesce(sum(net), 0) FROM settlement.batch_line \
                    WHERE account_id = '{account}'), \
                (SELECT coalesce(sum(p.amount), 0) FROM settlement.payout p \
                    JOIN settlement.batch b ON b.id = p.batch_id \
                    WHERE b.counterparty = '{c}' AND p.outcome = 'completed') \
                + (SELECT coalesce(sum(charge), 0) FROM settlement.batch \
                    WHERE counterparty = '{c}' AND state = 'paid') \
                + (SELECT coalesce(sum(amount - used), 0) FROM settlement.reserve_item \
                    WHERE counterparty = '{c}' AND released_in IS NULL) \
                + (SELECT coalesce(sum(payout + charge + carried_out), 0) FROM settlement.batch \
                    WHERE counterparty = '{c}' AND state = 'carried' AND carried_into IS NULL), \
                (SELECT count(*) FROM settlement.batch WHERE counterparty = '{c}' \
                    AND state NOT IN ('open', 'paid', 'carried'))"
        ));
        let lines = self.world.parts.state().lines.clone();
        let sum: i64 = lines.iter().map(|l| l.net).sum();
        let want = format!("{} {sum}|{sum}|0", lines.len());
        assert_eq!(found, want, "{c}");
        // A carried batch has paid nothing.
        let twice = self.world.ask(&format!(
            "SELECT count(*) FROM settlement.batch b JOIN settlement.payout p \
             ON p.batch_id = b.id WHERE b.counterparty = '{c}' AND b.state = 'carried' \
             AND p.outcome NOT IN ('failed', 'refused')"
        ));
        assert_eq!(twice, "0", "{c}");
        // No batch has moved money under two keys.
        let parts = self.world.parts.state();
        let moved = parts
            .payments
            .iter()
            .filter(|(_, p)| matches!(p, Payment::Completed { .. } | Payment::Returned { .. }));
        let mut batches: Vec<&str> = moved
            .map(|(key, _)| key.split('.').next().unwrap())
            .collect();
        let all = batches.len();
        batches.sort_unstable();
        batches.dedup();
        assert_eq!(batches.len(), all, "{c}");
    }
}

async fn sequences(from: u64, count: u64) {
    let db = Arc::clone(&World::new().await.db);
    for number in from..from + count {
        let mut run = Run::new(&db, number).await;
        for _ in 0..12 {
            run.step().await;
        }
        run.drain().await;
        run.check();
    }
    // The sequences have reached the way from `failed` to `carried`.
    let carried = World::on(db)
        .ask("SELECT count(*) > 0 FROM settlement.batch WHERE state = 'carried' AND attempt > 0");
    assert_eq!(carried, "t", "from {from}");
}

// Verifies: STL-010, STL-022, STL-023, STL-025.
#[tokio::test(flavor = "multi_thread")]
async fn three_hundred_random_sequences_lose_and_double_nothing() {
    tokio::join!(
        sequences(1, 50),
        sequences(51, 50),
        sequences(101, 50),
        sequences(151, 50),
        sequences(201, 50),
        sequences(251, 50),
    );
}
