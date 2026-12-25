// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Holds: what they reserve, how they are used, given back, prolonged and ended.

use kit_ids::{HoldId, Instant, LedgerAccountId};
use ledger::LedgerSide::{Credit, Debit};
use ledger::{
    CaptureHoldRequest, ExtendHoldRequest, Fault, HoldAndBalance, HoldEnding, HoldPlacement,
    Intent, LedgerHoldCapture, LedgerHoldExtension, LedgerHoldRelease, LedgerHoldState,
    LedgerPosting, ReleaseHoldRequest, StoredHold, StoredJournal,
};

use crate::world::{World, code, module, money, refusal};

pub(crate) fn intent(name: &str, key: &str) -> Intent {
    Intent {
        module: module(name),
        key: code(key),
    }
}

impl World {
    /// The moment this many milliseconds after now, by the clock of the database.
    pub(crate) fn later(&self, millis: i64) -> Instant {
        let now = self.db.ask(&format!(
            "SELECT floor(extract(epoch FROM clock_timestamp()) * 1000)::bigint + {millis}"
        ));
        Instant::from_unix_millis(now.parse().unwrap()).unwrap()
    }

    /// Returns when the clock of the database has passed this moment.
    pub(crate) async fn pass(&self, moment: Instant) {
        let question = format!(
            "SELECT clock_timestamp() > to_timestamp({}::numeric / 1000)",
            moment.unix_millis()
        );
        while self.db.ask(&question) != "t" {
            tokio::time::sleep(core::time::Duration::from_millis(20)).await;
        }
    }

    pub(crate) async fn place(
        &self,
        key: &str,
        account_id: LedgerAccountId,
        units: i64,
        ending: HoldEnding,
        expires_at: Instant,
    ) -> Result<HoldAndBalance, Fault> {
        let intent = intent("movement", key);
        let placement = HoldPlacement {
            account_id,
            amount: money(units),
            movement_id: self.movement(),
            expires_at,
            ending,
        };
        self.change("ledger.PlaceHold", async |ledger, tx| {
            ledger.place_hold(tx, &intent, &placement).await
        })
        .await
    }

    /// A hold that ends by decision in one hour.
    pub(crate) async fn held(&self, key: &str, account: LedgerAccountId, units: i64) -> HoldId {
        let end = self.later(3_600_000);
        let placed = self
            .place(key, account, units, HoldEnding::Decision, end)
            .await;
        placed.unwrap().hold.id
    }

    pub(crate) fn capturing(
        &self,
        key: &str,
        hold_id: HoldId,
        (from, to): (LedgerAccountId, LedgerAccountId),
        units: i64,
    ) -> (LedgerPosting, LedgerHoldCapture) {
        let posting = self.posting(key, &[(from, Debit, units), (to, Credit, units)]);
        let capture = LedgerHoldCapture {
            hold_id,
            amount: money(units),
            release_rest: false,
        };
        (posting, capture)
    }

    pub(crate) async fn capture(
        &self,
        (posting, capture): (LedgerPosting, LedgerHoldCapture),
    ) -> Result<(StoredHold, StoredJournal), Fault> {
        let request = CaptureHoldRequest { capture, posting };
        self.change("ledger.CaptureHold", async |ledger, tx| {
            ledger.capture_hold(tx, &request).await
        })
        .await
    }

    pub(crate) async fn release(
        &self,
        key: &str,
        hold_id: HoldId,
        units: Option<i64>,
    ) -> Result<HoldAndBalance, Fault> {
        let intent = intent("movement", key);
        let request = ReleaseHoldRequest {
            release: LedgerHoldRelease {
                hold_id,
                amount: units.map(money),
            },
        };
        self.change("ledger.ReleaseHold", async |ledger, tx| {
            ledger.release_hold(tx, &intent, &request).await
        })
        .await
    }

    async fn extend(
        &self,
        by: &str,
        key: &str,
        hold_id: HoldId,
        expires_at: Instant,
    ) -> Result<StoredHold, Fault> {
        let intent = intent(by, key);
        let request = ExtendHoldRequest {
            extension: LedgerHoldExtension {
                hold_id,
                expires_at,
            },
        };
        self.change("ledger.ExtendHold", async |ledger, tx| {
            ledger.extend_hold(tx, &intent, &request).await
        })
        .await
    }

    pub(crate) async fn sweep(&self) -> usize {
        self.change("ledger.SweepHolds", async |ledger, tx| {
            ledger.sweep_holds(tx, 100).await
        })
        .await
        .unwrap()
    }
}

// Verifies: LED-030, LED-031, LED-032.
// Example: LED-031/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_hold_is_used_in_parts_and_never_above_its_amount() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let id = world.held("h", wallet, 100).await;
    assert_eq!(world.amounts(wallet).await, (500, 100, 400));
    let first = world.capturing("c1", id, (wallet, bank), 60);
    let (hold, journal) = world.capture(first.clone()).await.unwrap();
    assert_eq!(hold.state, LedgerHoldState::Active);
    assert_eq!(hold.captured, money(60));
    assert_eq!(world.amounts(wallet).await, (440, 40, 400));
    let before = world.stored();
    let more = world.capturing("c2", id, (wallet, bank), 50);
    assert_eq!(refusal(world.capture(more).await), "WLT-1007 HOLD_EXCEEDED");
    let given = world.release("r0", id, Some(41)).await;
    assert_eq!(refusal(given), "WLT-1007 HOLD_EXCEEDED");
    // A capture that no line of the journal covers is refused.
    let mut uncovered = world.capturing("c3", id, (bank, wallet), 40);
    uncovered.1.amount = money(40);
    assert_eq!(
        refusal(world.capture(uncovered).await),
        "InvalidRequest { field: \"captures\" }"
    );
    assert_eq!(world.stored(), before, "nothing of a refused capture");
    let (_, again) = world.capture(first).await.unwrap();
    assert_eq!(again, journal, "the repeat gets the first journal");
    assert_eq!(world.stored(), before);
    world.release("r1", id, Some(10)).await.unwrap();
    let last = world.capturing("c4", id, (wallet, bank), 30);
    let (hold, _) = world.capture(last).await.unwrap();
    assert_eq!(hold.state, LedgerHoldState::Captured);
    assert_eq!(world.amounts(wallet).await, (410, 0, 410));
    world.agrees();
}

// Verifies: LED-030, LED-004.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_held_cannot_be_spent_or_held_again() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(100).await;
    world.held("h", wallet, 80).await;
    let before = world.stored();
    let spend = world.transfer("s", wallet, bank, 21);
    assert_eq!(
        refusal(world.post(&spend).await),
        "WLT-1003 INSUFFICIENT_FUNDS"
    );
    let end = world.later(3_600_000);
    let second = world
        .place("h2", wallet, 21, HoldEnding::Decision, end)
        .await;
    assert_eq!(refusal(second), "WLT-1003 INSUFFICIENT_FUNDS");
    let past = world.later(-1);
    let late = world
        .place("h3", wallet, 1, HoldEnding::Decision, past)
        .await;
    assert_eq!(refusal(late), "InvalidRequest { field: \"expires_at\" }");
    let long = world.later(31 * 24 * 3_600_000);
    let long = world.place("h4", wallet, 1, HoldEnding::Time, long).await;
    assert_eq!(refusal(long), "InvalidRequest { field: \"expires_at\" }");
    let none = world.place("h5", wallet, 0, HoldEnding::Time, end).await;
    assert_eq!(refusal(none), "InvalidRequest { field: \"amount\" }");
    let reused = world.place("h", wallet, 1, HoldEnding::Decision, end).await;
    assert_eq!(refusal(reused), "KeyReused");
    assert_eq!(world.stored(), before);
}

// Verifies: LED-035.
#[tokio::test(flavor = "multi_thread")]
async fn a_final_hold_takes_nothing_but_the_repeat() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(100).await;
    let id = world.held("h", wallet, 50).await;
    let first = world.release("r", id, None).await.unwrap();
    assert_eq!(first.hold.state, LedgerHoldState::Released);
    let before = world.stored();
    assert_eq!(world.release("r", id, None).await.unwrap(), first);
    let other = world.release("r", id, Some(1)).await;
    assert_eq!(refusal(other), "KeyReused");
    let new = world.release("r2", id, None).await;
    assert_eq!(refusal(new), "WLT-1006 HOLD_NOT_ACTIVE");
    let used = world
        .capture(world.capturing("c", id, (wallet, bank), 1))
        .await;
    assert_eq!(refusal(used), "WLT-1006 HOLD_NOT_ACTIVE");
    let longer = world
        .extend("movement", "e", id, world.later(7_200_000))
        .await;
    assert_eq!(refusal(longer), "WLT-1006 HOLD_NOT_ACTIVE");
    let unknown = HoldId::new(&*world.clock, &*world.random);
    assert_eq!(
        refusal(world.release("r3", unknown, None).await),
        "NotFound"
    );
    assert_eq!(world.stored(), before);
}

// Verifies: LED-036.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_placer_extends_and_a_timed_hold_has_a_longest_life() {
    let world = World::new().await;
    let (wallet, _) = world.funded(100).await;
    let end = world.later(3_600_000);
    let placed = world.place("h", wallet, 50, HoldEnding::Time, end).await;
    let id = placed.unwrap().hold.id;
    let next = world.later(7_200_000);
    let stranger = world.extend("lending", "e1", id, next).await;
    assert_eq!(refusal(stranger), "NotFound");
    for wrong in [end, world.later(31 * 24 * 3_600_000)] {
        let refused = world.extend("movement", "e2", id, wrong).await;
        assert_eq!(refusal(refused), "InvalidRequest { field: \"expires_at\" }");
    }
    let extended = world.extend("movement", "e3", id, next).await.unwrap();
    assert_eq!(extended.expires_at, next);
    let again = world.extend("movement", "e3", id, next).await.unwrap();
    assert_eq!(again, extended);
}

// Verifies: LED-033, LED-034, LED-037.
// Example: LED-037/a.
#[tokio::test(flavor = "multi_thread")]
async fn at_its_time_a_timed_hold_ends_and_one_for_a_decision_stays() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(300).await;
    let end = world.later(1500);
    let timed = world.place("t", wallet, 100, HoldEnding::Time, end).await;
    let timed = timed.unwrap().hold.id;
    let waiting = world
        .place("d", wallet, 100, HoldEnding::Decision, end)
        .await;
    let waiting = waiting.unwrap().hold.id;
    assert_eq!(world.sweep().await, 0, "not before its time");
    world.pass(end).await;
    // Also before the sweep has come by, the capture of an ended hold is refused.
    let late = world
        .capture(world.capturing("c1", timed, (wallet, bank), 100))
        .await;
    assert_eq!(refusal(late), "WLT-1006 HOLD_NOT_ACTIVE");
    assert_eq!(world.sweep().await, 2);
    assert_eq!(world.sweep().await, 0, "each only once");
    assert_eq!(world.events("holdExpired"), "1");
    assert_eq!(world.events("holdOverdue"), "1");
    assert_eq!(world.amounts(wallet).await, (300, 100, 200));
    let gone = world.release("r", timed, None).await;
    assert_eq!(refusal(gone), "WLT-1006 HOLD_NOT_ACTIVE");
    let taken = world.capture(world.capturing("c2", waiting, (wallet, bank), 100));
    assert_eq!(taken.await.unwrap().0.state, LedgerHoldState::Captured);
    assert_eq!(world.amounts(wallet).await, (200, 0, 200));
    world.agrees();
}

// Verifies: LED-034.
// Example: LED-034/a.
#[tokio::test(flavor = "multi_thread")]
async fn of_a_capture_and_the_end_at_the_same_time_exactly_one_succeeds() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(1000).await;
    let mut taken = 0;
    // Holds that end earlier and later than the moment of the capture.
    for round in 0..12_i64 {
        let end = world.later(150);
        let key = format!("h{round}");
        let placed = world.place(&key, wallet, 10, HoldEnding::Time, end);
        let id = placed.await.unwrap().hold.id;
        let early = world.later(0).unix_millis() + round * 30;
        world.pass(Instant::from_unix_millis(early).unwrap()).await;
        let capture = world.capturing(&format!("c{round}"), id, (wallet, bank), 10);
        let (captured, _) = tokio::join!(world.capture(capture), world.sweep());
        world.pass(end).await;
        world.sweep().await;
        match captured {
            Ok((hold, _)) => {
                assert_eq!(hold.released, money(0));
                taken += 10;
            }
            refused => assert_eq!(refusal(refused), "WLT-1006 HOLD_NOT_ACTIVE"),
        }
        assert_eq!(world.amounts(wallet).await, (1000 - taken, 0, 1000 - taken));
    }
    assert!(taken < 120, "the last ones came too late");
    world.agrees();
}

// Verifies: LED-005.
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_or_closed_account_takes_no_hold() {
    let world = World::new().await;
    let (wallet, _) = world.funded(100).await;
    let empty = world.account("2000").await;
    let block = ledger::SetAccountStatusRequest {
        account_id: wallet,
        status: ledger::LedgerAccountStatus::DebitBlocked,
        reason_code: code("review"),
    };
    let close = ledger::CloseAccountRequest { account_id: empty };
    let by = module("guard");
    world
        .change("ledger.SetAccountStatus", async |ledger, tx| {
            ledger.set_account_status(tx, &by, &block).await?;
            ledger.close_account(tx, &by, &close).await
        })
        .await
        .unwrap();
    let before = world.stored();
    let end = world.later(3_600_000);
    let blocked = world.place("h", wallet, 1, HoldEnding::Decision, end).await;
    assert_eq!(refusal(blocked), "WLT-1002 ACCOUNT_BLOCKED");
    let closed = world.place("c", empty, 1, HoldEnding::Decision, end).await;
    assert_eq!(refusal(closed), "WLT-1004 ACCOUNT_CLOSED");
    assert_eq!(world.stored(), before);
}
