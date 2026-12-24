// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Many transactions at once, and processes that are killed in the middle of one.

use core::future::Future;
use core::pin::Pin;
use core::task::Poll;
use core::time::Duration;

use kit_db::{Cause, Database, Limits};
use kit_ids::LedgerAccountId;
use ledger::LedgerSide::{Credit, Debit};
use ledger::{Fault, HoldEnding, LedgerPosting, PostRequest, StoredJournal};

use crate::world::{World, date, refusal};

/// The answers of pieces of work that run at the same time, in their order.
pub(crate) async fn at_once<F: Future>(work: Vec<F>) -> Vec<F::Output> {
    let mut waiting: Vec<Option<Pin<Box<F>>>> =
        work.into_iter().map(|w| Some(Box::pin(w))).collect();
    let mut done: Vec<Option<F::Output>> = waiting.iter().map(|_| None).collect();
    core::future::poll_fn(|cx| {
        for (slot, answer) in waiting.iter_mut().zip(&mut done) {
            if let Some(work) = slot
                && let Poll::Ready(value) = work.as_mut().poll(cx)
            {
                *answer = Some(value);
                *slot = None;
            }
        }
        if waiting.iter().all(Option::is_none) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    done.into_iter().flatten().collect()
}

impl World {
    /// The connections of another replica of the program.
    fn replica(&self) -> Database {
        let limits = Limits {
            connections: 4,
            statement: Duration::from_secs(30),
            lock_wait: Duration::from_secs(30),
        };
        self.db.open("engine", limits)
    }

    pub(crate) async fn post_on(
        &self,
        replica: &Database,
        posting: LedgerPosting,
    ) -> Result<StoredJournal, Fault> {
        let request = PostRequest { posting };
        kit_testdb::context(replica, "movement")
            .transaction(Cause::operation("ledger.Post"), async |tx| {
                self.ledger.post(tx, &request).await
            })
            .await
    }

    /// Positions without gap or repeat, every balance after a line that of the lines before it,
    /// and no balance below its floor at any position.
    pub(crate) fn positions_hold(&self) {
        let wrong = self.db.ask(
            "SELECT count(*) FROM (
                SELECT coalesce(l.account_seq, r.account_seq) AS seq,
                    coalesce(l.balance_after, r.balance_after) AS after, b.lowest,
                    sum(CASE l.side WHEN b.normal_side THEN l.amount ELSE -l.amount END)
                        OVER own AS running, row_number() OVER own AS place
                FROM ledger.line AS l JOIN ledger.balance AS b USING (account_id)
                LEFT JOIN ledger.rolled_line AS r USING (journal_id, line_no)
                WHERE coalesce(l.account_seq, r.account_seq) IS NOT NULL
                WINDOW own AS (PARTITION BY l.account_id
                    ORDER BY coalesce(l.account_seq, r.account_seq))
             ) AS s WHERE seq <> place OR after <> running OR running < lowest",
        );
        assert_eq!(wrong, "0");
        self.agrees();
    }

    fn journals(&self) -> String {
        self.db.ask("SELECT count(*) FROM ledger.journal")
    }
}

// Verifies: LED-004, LED-014, LED-015.
// Example: LED-004/a.
#[tokio::test(flavor = "multi_thread")]
async fn of_fifty_transfers_at_once_on_three_replicas_as_many_succeed_as_there_is_money() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(10_000).await;
    let replicas = [world.replica(), world.replica(), world.replica()];
    let transfers = replicas
        .iter()
        .cycle()
        .zip(0..50)
        .map(|(replica, no)| {
            let posting = world.transfer(&format!("t{no}"), wallet, bank, 300);
            world.post_on(replica, posting)
        })
        .collect();
    let answers = at_once(transfers).await;
    let succeeded = answers.iter().filter(|answer| answer.is_ok()).count();
    assert_eq!(succeeded, 33);
    for refused in answers.into_iter().filter(Result::is_err) {
        assert_eq!(refusal(refused), "WLT-1003 INSUFFICIENT_FUNDS");
    }
    assert_eq!(world.amounts(wallet).await, (100, 0, 100));
    world.positions_hold();
}

// Verifies: LED-004, LED-014.
#[tokio::test(flavor = "multi_thread")]
async fn of_fifty_holds_at_once_as_many_succeed_as_there_is_money() {
    let world = World::new().await;
    let (wallet, _) = world.funded(10_000).await;
    let end = world.later(3_600_000);
    let keys: Vec<String> = (0..50).map(|no| format!("h{no}")).collect();
    let holds = keys
        .iter()
        .map(|key| world.place(key, wallet, 300, HoldEnding::Decision, end))
        .collect();
    let answers = at_once(holds).await;
    assert_eq!(answers.iter().filter(|answer| answer.is_ok()).count(), 33);
    assert_eq!(world.amounts(wallet).await, (10_000, 9_900, 100));
    world.agrees();
}

// Verifies: LED-011, LED-013.
#[tokio::test(flavor = "multi_thread")]
async fn one_key_at_the_same_moment_gives_one_journal() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(100).await;
    let replica = world.replica();
    let posting = world.transfer("same", wallet, bank, 60);
    let repeats = (0..8)
        .map(|_| world.post_on(&replica, posting.clone()))
        .collect();
    let answers: Vec<_> = at_once(repeats)
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert!(answers.iter().all(|journal| *journal == answers[0]));
    assert_eq!(world.journals(), "2");
    assert_eq!(world.amounts(wallet).await, (40, 0, 40));
}

// Verifies: LED-004, LED-010, LED-015.
#[tokio::test(flavor = "multi_thread")]
async fn crossing_transfers_neither_block_each_other_nor_lose_money() {
    let world = World::new().await;
    let accounts: Vec<LedgerAccountId> = {
        let mut all = Vec::new();
        for _ in 0..3 {
            all.push(world.funded(40).await.0);
        }
        all
    };
    let replica = world.replica();
    let transfers = (0..60_usize)
        .map(|no| {
            let (from, to) = (accounts[no % 3], accounts[(no + 1 + no / 3 % 2) % 3]);
            let units = i64::try_from(1 + no * 7 % 31).unwrap();
            let posting = world.transfer(&format!("x{no}"), from, to, units);
            world.post_on(&replica, posting)
        })
        .collect();
    for answer in at_once(transfers).await {
        if answer.is_err() {
            assert_eq!(refusal(answer), "WLT-1003 INSUFFICIENT_FUNDS");
        }
    }
    let mut total = 0;
    for account in accounts {
        total += world.amounts(account).await.0;
    }
    assert_eq!(total, 120);
    world.positions_hold();
}

// Verifies: LED-011.
// Example: LED-011/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_process_killed_between_two_inserts_leaves_nothing() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(100).await;
    let held = world.held("h", wallet, 20).await;
    let lines = [
        (wallet, Debit, 10),
        (wallet, Debit, 10),
        (bank, Credit, 5),
        (bank, Credit, 5),
        (bank, Credit, 10),
    ];
    let mut posting = world.posting("five", &lines);
    posting.captures = vec![world.capturing("unused", held, (wallet, bank), 20).1];
    let _ = world.db.ask(
        "CREATE FUNCTION ledger.kill_process() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
         AS $$ BEGIN PERFORM pg_terminate_backend(pg_backend_pid()); RETURN NEW; END $$",
    );
    let _ = world.db.ask(
        "CREATE TRIGGER kill_process BEFORE INSERT ON ledger.line FOR EACH ROW
         WHEN (NEW.line_no = 4) EXECUTE FUNCTION ledger.kill_process()",
    );
    let before = world.stored();
    let killed = world.post(&posting).await;
    assert!(matches!(killed, Err(Fault::Database(_))), "{killed:?}");
    assert_eq!(world.stored(), before);
    assert_eq!(world.amounts(wallet).await, (100, 20, 80));
    let _ = world.db.ask("DROP TRIGGER kill_process ON ledger.line");
    let first = world.post(&posting).await.unwrap();
    assert_eq!(world.post(&posting).await.unwrap(), first);
    assert_eq!(world.journals(), "2");
    assert_eq!(world.amounts(wallet).await, (80, 0, 80));
    world.positions_hold();
}

// Verifies: LED-011, LED-023.
#[tokio::test(flavor = "multi_thread")]
async fn a_process_killed_before_the_commit_leaves_nothing() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(100).await;
    let request = PostRequest {
        posting: world.transfer("lost", wallet, bank, 10),
    };
    let before = world.stored();
    let lost = world
        .change("ledger.Post", async |ledger, tx| {
            ledger.post(tx, &request).await?;
            let killed = world.db.ask(
                "SELECT count(pg_terminate_backend(pid, 10000)) FROM pg_stat_activity
                 WHERE datname = current_database() AND usename = 'engine'
                    AND state = 'idle in transaction'",
            );
            assert_eq!(killed, "1");
            Ok(())
        })
        .await;
    assert!(matches!(lost, Err(Fault::Database(_))), "{lost:?}");
    assert_eq!(world.stored(), before);
    world.post(&request.posting).await.unwrap();
    assert_eq!(world.journals(), "2");
}

// Verifies: LED-017.
// Example: LED-017/a.
#[tokio::test(flavor = "multi_thread")]
async fn while_the_day_changes_every_journal_gets_one_of_the_two_days() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(1000).await;
    let replica = world.replica();
    let posts = |from: usize| {
        let work = (from..from + 30)
            .map(|no| {
                let posting = world.transfer(&format!("d{no}"), wallet, bank, 1);
                world.post_on(&replica, posting)
            })
            .collect();
        at_once(work)
    };
    let (during, ()) = tokio::join!(posts(0), world.turn("2026-03-11"));
    let after = posts(30).await;
    let days = [date("2026-03-10"), date("2026-03-11")];
    for journal in during.into_iter().map(Result::unwrap) {
        assert!(days.contains(&journal.business_date));
    }
    for journal in after.into_iter().map(Result::unwrap) {
        assert_eq!(journal.business_date, days[1]);
    }
    world.positions_hold();
}
