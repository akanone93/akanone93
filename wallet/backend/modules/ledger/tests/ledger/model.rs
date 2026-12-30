// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Generated sequences of journals and holds, compared with a model in memory.

use kit_ids::{HoldId, LedgerAccountId};
use kit_money::{Currency, Money};
use ledger::LedgerSide::{Credit, Debit};
use ledger::{LedgerPosting, LedgerPostingLine, LedgerSide, OpenAccountRequest, StoredJournal};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;

use crate::world::{World, money, refusal};

const SHORT: &str = "WLT-1003 INSUFFICIENT_FUNDS";

#[derive(Clone, Debug)]
enum Step {
    Transfer(usize, usize, i64, i64),
    Exchange(usize, i64, i64, i64),
    Hold(usize, i64),
    Release(usize, Option<i64>),
    Capture(usize, i64, bool),
    Repeat(usize, bool),
}

fn step() -> impl Strategy<Value = Step> {
    let off = prop_oneof![4 => Just(0_i64), 1 => 1..3_i64];
    prop_oneof![
        4 => (0..4_usize, 1..4_usize, 1..90_i64, off.clone())
            .prop_map(|(from, step, units, off)| Step::Transfer(from, (from + step) % 4, units, off)),
        2 => (0..4_usize, 1..60_i64, 1..60_i64, off)
            .prop_map(|(from, x, y, off)| Step::Exchange(from, x, y, off)),
        3 => (0..4_usize, 1..90_i64).prop_map(|(account, units)| Step::Hold(account, units)),
        2 => (0..8_usize, proptest::option::of(1..60_i64))
            .prop_map(|(hold, units)| Step::Release(hold, units)),
        3 => (0..8_usize, 1..60_i64, any::<bool>())
            .prop_map(|(hold, units, rest)| Step::Capture(hold, units, rest)),
        2 => (0..16_usize, any::<bool>()).prop_map(|(old, change)| Step::Repeat(old, change)),
    ]
}

/// An amount in the other currency.
fn usd(units: i64) -> Money {
    Money::new(Currency::parse("USD").unwrap(), units)
}

struct Model<'a> {
    world: &'a World,
    case: u32,
    /// Four wallets, the last with an overdraft of 50; their booked and held amounts.
    wallets: [LedgerAccountId; 4],
    booked: [i64; 4],
    held: [i64; 4],
    bank: LedgerAccountId,
    /// The exchange positions of both currencies and a wallet in the other one, with their
    /// booked amounts on the normal side.
    other: [LedgerAccountId; 3],
    other_booked: [i64; 3],
    /// Each hold with its wallet and its rest.
    holds: Vec<(HoldId, usize, i64)>,
    posted: Vec<(LedgerPosting, StoredJournal)>,
    keys: u32,
}

impl<'a> Model<'a> {
    async fn new(world: &'a World, case: u32) -> Self {
        let mut wallets = [world.funded(100).await.0; 4];
        for wallet in wallets.iter_mut().take(3).skip(1) {
            *wallet = world.funded(100).await.0;
        }
        wallets[3] = world.overdraft_account(50).await;
        let bank = world.account("1000").await;
        let mut other = [bank; 3];
        for (account, (code, currency)) in
            other
                .iter_mut()
                .zip([("1400", "ETB"), ("1400", "USD"), ("2000", "USD")])
        {
            let request = OpenAccountRequest {
                currency: Currency::parse(currency).unwrap(),
                ..world.request(code)
            };
            *account = world.open(request).await.unwrap().id;
        }
        Self {
            world,
            case,
            wallets,
            booked: [100, 100, 100, 0],
            held: [0; 4],
            bank,
            other,
            other_booked: [0; 3],
            holds: Vec::new(),
            posted: Vec::new(),
            keys: 0,
        }
    }

    fn key(&mut self) -> String {
        self.keys += 1;
        format!("m{}/{}", self.case, self.keys)
    }

    fn available(&self, wallet: usize) -> i64 {
        let limit = if wallet == 3 { 50 } else { 0 };
        self.booked[wallet] - self.held[wallet] + limit
    }

    async fn post(&mut self, posting: LedgerPosting, wanted: Option<&str>) -> bool {
        let answer = self.world.post(&posting).await;
        if let Some(wanted) = wanted {
            assert_eq!(refusal(answer), wanted, "{posting:?}");
            return false;
        }
        self.posted.push((posting, answer.unwrap()));
        true
    }

    async fn run(&mut self, step: Step) {
        match step {
            Step::Transfer(from, to, units, off) => self.transfer(from, to, units, off).await,
            Step::Exchange(from, x, y, off) => self.exchange(from, x, y, off).await,
            Step::Hold(wallet, units) => self.hold(wallet, units).await,
            Step::Release(no, units) => self.release(no, units).await,
            Step::Capture(no, units, rest) => self.capture(no, units, rest).await,
            Step::Repeat(no, change) => self.repeat(no, change).await,
        }
    }

    async fn transfer(&mut self, from: usize, to: usize, units: i64, off: i64) {
        let lines = [
            (self.wallets[from], Debit, units),
            (self.wallets[to], Credit, units + off),
        ];
        let posting = self.world.posting(&self.key(), &lines);
        let wanted = if off != 0 {
            Some("WLT-1000 JOURNAL_UNBALANCED")
        } else {
            (self.available(from) < units).then_some(SHORT)
        };
        if self.post(posting, wanted).await {
            self.booked[from] -= units;
            self.booked[to] += units;
        }
    }

    async fn exchange(&mut self, from: usize, x: i64, y: i64, off: i64) {
        let [position, position_usd, wallet_usd] = self.other;
        let line = |account_id, side: LedgerSide, amount| LedgerPostingLine {
            account_id,
            side,
            amount,
        };
        let mut posting = self.world.posting(&self.key(), &[]);
        posting.lines = vec![
            line(self.wallets[from], Debit, money(x)),
            line(position, Credit, money(x)),
            line(position_usd, Debit, usd(y + off)),
            line(wallet_usd, Credit, usd(y)),
        ];
        let wanted = if off != 0 {
            Some("WLT-1000 JOURNAL_UNBALANCED")
        } else {
            (self.available(from) < x).then_some(SHORT)
        };
        if self.post(posting, wanted).await {
            self.booked[from] -= x;
            self.other_booked[0] -= x;
            self.other_booked[1] += y;
            self.other_booked[2] += y;
        }
    }

    async fn hold(&mut self, wallet: usize, units: i64) {
        let end = self.world.later(3_600_000);
        let key = self.key();
        let placed = self
            .world
            .place(
                &key,
                self.wallets[wallet],
                units,
                ledger::HoldEnding::Decision,
                end,
            )
            .await;
        if self.available(wallet) < units {
            assert_eq!(refusal(placed), SHORT);
        } else {
            self.holds.push((placed.unwrap().hold.id, wallet, units));
            self.held[wallet] += units;
        }
    }

    async fn release(&mut self, no: usize, units: Option<i64>) {
        let Some(index) = no.checked_rem(self.holds.len()) else {
            return;
        };
        let (id, wallet, rest) = self.holds[index];
        let key = self.key();
        let answer = self.world.release(&key, id, units).await;
        if rest == 0 {
            assert_eq!(refusal(answer), "WLT-1006 HOLD_NOT_ACTIVE");
        } else if units.is_some_and(|units| units > rest) {
            assert_eq!(refusal(answer), "WLT-1007 HOLD_EXCEEDED");
        } else {
            answer.unwrap();
            let given = units.unwrap_or(rest);
            self.holds[index].2 -= given;
            self.held[wallet] -= given;
        }
    }

    async fn capture(&mut self, no: usize, units: i64, release_rest: bool) {
        let Some(index) = no.checked_rem(self.holds.len()) else {
            return;
        };
        let (id, wallet, rest) = self.holds[index];
        let key = self.key();
        let ends = (self.wallets[wallet], self.bank);
        let (mut posting, mut capture) = self.world.capturing(&key, id, ends, units);
        capture.release_rest = release_rest;
        let answer = self.world.capture((posting.clone(), capture.clone())).await;
        if rest == 0 {
            assert_eq!(refusal(answer), "WLT-1006 HOLD_NOT_ACTIVE");
        } else if units > rest {
            assert_eq!(refusal(answer), "WLT-1007 HOLD_EXCEEDED");
        } else {
            posting.captures.push(capture);
            self.posted.push((posting, answer.unwrap().1));
            let freed = if release_rest { rest } else { units };
            self.holds[index].2 -= freed;
            self.held[wallet] -= freed;
            self.booked[wallet] -= units;
        }
    }

    async fn repeat(&mut self, no: usize, change: bool) {
        let Some(index) = no.checked_rem(self.posted.len()) else {
            return;
        };
        let (mut posting, stored) = self.posted[index].clone();
        if change {
            posting.movement_id = self.world.movement();
            assert_eq!(refusal(self.world.post(&posting).await), "KeyReused");
        } else {
            let again = self.world.post(&posting).await.unwrap();
            assert_eq!(again, stored);
        }
    }

    async fn agrees(&self) {
        for (wallet, id) in self.wallets.iter().enumerate() {
            let (booked, held, _) = self.world.amounts(*id).await;
            assert_eq!((booked, held), (self.booked[wallet], self.held[wallet]));
        }
        for (id, booked) in self.other.iter().zip(self.other_booked) {
            let balance = self.world.balance(*id).await;
            assert_eq!(balance.booked.minor_units(), booked);
        }
    }
}

// Verifies: LED-004, LED-010, LED-013, LED-015, LED-021, LED-031.
// Example: LED-010/b.
#[tokio::test(flavor = "multi_thread")]
async fn the_ledger_does_what_the_model_does() {
    let world = World::new().await;
    // The same sequences in every run.
    let mut runner = TestRunner::deterministic();
    let steps = proptest::collection::vec(step(), 50);
    for case in 0..6 {
        let mut model = Model::new(&world, case).await;
        for step in steps.new_tree(&mut runner).unwrap().current() {
            model.run(step).await;
        }
        model.agrees().await;
        world.positions_hold();
    }
}
