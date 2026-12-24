// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The ledger passes the checks of its interface on a real database. A situation of the samples
//! is made with the functions of the ledger; then its IDs and times are set to those of the
//! samples by the owner of the database.

use core::time::Duration;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Declared, Door, Halted, Operation, enter, leave};
use kit_db::{Cause, DbError};
use kit_ids::{HoldId, Instant, LedgerAccountId};
use kit_money::{Currency, Money};
use ledger::LedgerSide::{Credit, Debit};
use ledger::{
    CloseAccountRequest, HoldEnding, HoldPlacement, LedgerAccountStatus, LedgerApi, LedgerPosting,
    LedgerPostingLine, LedgerSide, OPERATIONS, SetAccountStatusRequest, Settings, op,
};

use crate::holds::intent;
use crate::world::{World, code, date, module, settings};

kit_db::queries! {
    module = "ledger", list = COUNTS;
    /// What a second effect of a repeat would add to.
    read CountEffects = "tests/queries/count_effects.sql": () -> (i64);
}

/// How many situations of one kind are made at once.
const AHEAD: usize = 4;

const MOVEMENT: &str = "mov_01m8qedc00e008000000000001";
const OPENED: &str = "2026-12-01T09:15:04.120Z";
const HOLD_END: &str = "2099-12-08T09:15:04.120Z";

/// The ID of the samples with this end.
fn sample(prefix: &str, end: &str) -> String {
    format!("{prefix}_01m8qedc00e0080000000000{end}")
}

/// The UUID of an ID as the database writes it.
fn uuid(id: &str) -> String {
    const DIGITS: &str = "0123456789abcdefghjkmnpqrstvwxyz";
    let (_, text) = id.split_once('_').unwrap();
    let number = text.chars().fold(0_u128, |all, digit| {
        (all << 5) | u128::try_from(DIGITS.find(digit).unwrap()).unwrap()
    });
    format!("{number:032x}")
}

/// The tables that a situation changes.
const TABLES: [&str; 11] = [
    "account",
    "account_change",
    "balance",
    "journal",
    "journal_key",
    "line",
    "unsealed",
    "hold",
    "hold_change",
    "day",
    "day_balance",
];

/// Changes what no function of the ledger can change, all in one session.
fn by_the_owner(world: &World, statements: &[String]) {
    let switch = |to: &str| {
        let each = TABLES.map(|table| format!("ALTER TABLE ledger.{table} {to} TRIGGER ALL;"));
        each.join(" ")
    };
    let _ = world.db.ask(&format!(
        "{} {} {}
         ALTER TABLE ledger.account ENABLE ALWAYS TRIGGER account_change;
         ALTER TABLE ledger.hold ENABLE ALWAYS TRIGGER hold_change",
        switch("DISABLE"),
        statements.join(" "),
        switch("ENABLE")
    ));
}

/// Gives a row, and every row that names it, the ID of the samples.
fn rename(old: &str, new: &str) -> String {
    format!(
        "DO $$ DECLARE c record; BEGIN
            FOR c IN SELECT table_name, column_name FROM information_schema.columns
                WHERE table_schema = 'ledger' AND udt_name = 'uuid'
                    AND table_name = ANY ('{{{}}}'::text[]) LOOP
                EXECUTE format('UPDATE ledger.%I SET %I = %L WHERE %I = %L', c.table_name,
                    c.column_name, '{}'::uuid, c.column_name, '{}'::uuid);
            END LOOP;
         END $$;",
        TABLES.join(","),
        uuid(new),
        uuid(old)
    )
}

/// What makes the day before a closed one with the balance of the first account, without a
/// proof, so that the first proof of a sample has the number 1.
fn closed_day() -> String {
    format!(
        "ALTER TABLE ledger.day DROP CONSTRAINT day_closed_is_proven,
             DROP CONSTRAINT day_settled_has_number;
         UPDATE ledger.day SET state = 'closed', closed_at = now(), settled_at = now()
             WHERE business_date = '2026-11-30';
         INSERT INTO ledger.day_balance (account_id, business_date, booked_debit,
             booked_credit, cause_id)
         VALUES ('{}', '2026-11-30', 0, 10000, gen_random_uuid())
         ON CONFLICT (account_id, business_date) DO NOTHING;",
        uuid(&sample("lac", "01"))
    )
}

fn xaf(units: i64) -> Money {
    Money::new(Currency::parse("XAF").unwrap(), units)
}

impl World {
    async fn sample_account(&self, chart: &str, owner: Option<&str>) -> LedgerAccountId {
        let owner = owner.map(|end| kit_contract::EntityRef::parse(&sample("wal", end)).unwrap());
        let request = ledger::OpenAccountRequest {
            owner_ref: owner,
            currency: Currency::parse("XAF").unwrap(),
            ..self.request(chart)
        };
        self.open(request).await.unwrap().id
    }

    fn sample_posting(
        &self,
        key: &str,
        kind: &str,
        lines: [(LedgerAccountId, LedgerSide, i64); 2],
    ) -> LedgerPosting {
        let mut posting = self.posting(key, &[]);
        posting.movement_id = kit_ids::MovementId::parse(MOVEMENT).unwrap();
        posting.kind = code(kind);
        posting.lines = lines
            .into_iter()
            .map(|(account_id, side, units)| LedgerPostingLine {
                account_id,
                side,
                amount: xaf(units),
            })
            .collect();
        posting
    }

    /// Posts, and answers the statement that gives the journal its ID of the samples.
    async fn sample_journal(&self, posting: &LedgerPosting, end: &str) -> String {
        let journal = self.post(posting).await.unwrap();
        rename(&journal.id.to_string(), &sample("jnl", end))
    }

    async fn sample_hold(
        &self,
        account_id: LedgerAccountId,
        expires_at: Instant,
        ending: HoldEnding,
    ) -> String {
        let intent = intent("ledger", "seed:hold");
        let placement = HoldPlacement {
            account_id,
            amount: xaf(100),
            movement_id: kit_ids::MovementId::parse(MOVEMENT).unwrap(),
            expires_at,
            ending,
        };
        let placed = self
            .change("ledger.PlaceHold", async |ledger, tx| {
                ledger.place_hold(tx, &intent, &placement).await
            })
            .await
            .unwrap();
        let id: HoldId = placed.hold.id;
        rename(&id.to_string(), &sample("hld", "01"))
    }

    async fn sample_status(&self, account_id: LedgerAccountId, given: &str) {
        let by = module("ledger");
        if given == "the second account is closed" {
            let request = CloseAccountRequest { account_id };
            self.change("ledger.CloseAccount", async |ledger, tx| {
                ledger.close_account(tx, &by, &request).await
            })
            .await
            .unwrap();
            return;
        }
        let request = SetAccountStatusRequest {
            account_id,
            status: LedgerAccountStatus::DebitBlocked,
            reason_code: code("review"),
        };
        self.change("ledger.SetAccountStatus", async |ledger, tx| {
            ledger.set_account_status(tx, &by, &request).await
        })
        .await
        .unwrap();
    }

    /// The situation of a sample: two accounts, the first with 10,000 since the day before.
    async fn sample_situation(given: &str) -> Self {
        let lines: Settings = settings();
        let lines = if given == "a journal may have ten lines" {
            lines.with_max_lines(10).unwrap()
        } else {
            lines
        };
        let world = Self::without_day(lines).await;
        world.turn("2026-11-30").await;
        let bank = world.sample_account("1000", None).await;
        let first = world.sample_account("2000", Some("01")).await;
        let second = world.sample_account("2000", Some("02")).await;
        let funding = [(bank, Debit, 10_000), (first, Credit, 10_000)];
        let funding = world.sample_posting("seed:funding", "transfer", funding);
        let mut owner = vec![world.sample_journal(&funding, "02").await];
        world.turn("2026-12-01").await;
        match given {
            "the first account is blocked for debits" => world.sample_status(first, given).await,
            "the second account is closed" => world.sample_status(second, given).await,
            "the first journal is posted" | "the first journal is reversed" => {
                let lines = [(first, Debit, 300), (second, Credit, 300)];
                let key = format!("{MOVEMENT}:1:transfer");
                let posting = world.sample_posting(&key, "transfer", lines);
                owner.push(world.sample_journal(&posting, "01").await);
                if given == "the first journal is reversed" {
                    let lines = [(second, Debit, 300), (first, Credit, 300)];
                    let mut reversal = world.sample_posting("seed:reversal", "reversal", lines);
                    reversal.reverses =
                        Some(kit_ids::JournalId::parse(&sample("jnl", "01")).unwrap());
                    // The reversal names the ID of the samples, so it has to exist.
                    by_the_owner(&world, &owner);
                    owner.clear();
                    world.post(&reversal).await.unwrap();
                }
            }
            "a hold of 100 on the first account" => {
                let end = Instant::parse(HOLD_END).unwrap();
                owner.push(world.sample_hold(first, end, HoldEnding::Decision).await);
            }
            "the hold has expired" => {
                let end = world.later(500);
                owner.push(world.sample_hold(first, end, HoldEnding::Time).await);
                by_the_owner(&world, &owner);
                owner.clear();
                world.pass(end).await;
                world.sweep().await;
            }
            _ => {}
        }
        for (account, end) in [(first, "01"), (second, "02")] {
            let id = sample("lac", end);
            owner.push(rename(&account.to_string(), &id));
            owner.push(format!(
                "UPDATE ledger.account SET opened_at = '{OPENED}' WHERE id = '{}';",
                uuid(&id)
            ));
        }
        match given {
            "" => owner.push(closed_day()),
            "the day is closed" => {
                let mut context = world.context();
                let left = world.ledger.close_days(&mut context, Duration::ZERO).await;
                assert_eq!(left.unwrap(), Vec::new());
            }
            _ => {}
        }
        by_the_owner(&world, &owner);
        if given == "a full proof has succeeded" {
            world.full_proof_of("2026-12-01").await;
        }
        world
    }

    async fn full_proof_of(&self, day: &str) {
        let number = self
            .change("ledger.RunProof", async |ledger, tx| {
                let day = Some(date(day));
                ledger
                    .start_proof(tx, ledger::LedgerProofKind::Full, day, day)
                    .await
            })
            .await
            .unwrap();
        let mut context = self.context();
        let proof = self.ledger.check_proof(&mut context, number).await;
        assert_eq!(proof.unwrap().differences, Vec::new());
    }

    /// What a second effect of a repeat would add to.
    async fn effects(&self) -> usize {
        let count = self
            .context()
            .read_boxed(|rx| Box::pin(async move { rx.optional::<CountEffects>(()).await }))
            .await
            .unwrap();
        usize::try_from(count.unwrap().0).unwrap()
    }
}

/// Why a transaction of a call was not completed.
enum Stop {
    Halted(Halted),
    Database(DbError),
}

impl From<DbError> for Stop {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl Stop {
    fn halted(self) -> Halted {
        match self {
            Self::Halted(halted) => halted,
            Self::Database(error) => panic!("the database did not answer: {error}"),
        }
    }
}

/// Situations made ahead, by their description.
type Ready = Arc<Mutex<BTreeMap<String, Vec<World>>>>;

/// One situation in use. One that no change has reached goes back and serves the next case of
/// its kind, so that the many cases that are refused at the door or only read share it.
struct Real {
    world: Option<World>,
    before: usize,
    changed: AtomicBool,
    given: String,
    ready: Ready,
}

impl Real {
    fn world(&self) -> &World {
        self.world.as_ref().unwrap()
    }
}

impl Drop for Real {
    fn drop(&mut self) {
        let unchanged = !self.changed.load(Ordering::SeqCst);
        if let Some(world) = self.world.take().filter(|_| unchanged) {
            let mut ready = self.ready.lock().unwrap();
            ready.entry(self.given.clone()).or_default().push(world);
        }
    }
}

macro_rules! writes {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let name = <op::$op as Declared>::OPERATION.full_name;
        $door.changed.store(true, Ordering::SeqCst);
        let ledger = &$door.world().ledger;
        let mut context = $door.world().context();
        let answer = context
            .transaction_boxed(Cause::operation(name), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let answer = LedgerApi::$method(ledger, tx, admitted, request).await;
                    answer.map_err(|refusal| Stop::Halted(refusal.pass().into()))
                })
            })
            .await
            .map_err(Stop::halted)?;
        Ok(leave(&answer))
    }};
}

macro_rules! reads {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.world().context();
        let answer = LedgerApi::$method(&$door.world().ledger, &mut context, &admitted, request)
            .await
            .map_err(|refusal| Halted::from(refusal.pass()))?;
        Ok(leave(&answer))
    }};
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "OpenAccount" => writes!(self, call, request, OpenAccount, open_account),
            "SetAccountStatus" => {
                writes!(self, call, request, SetAccountStatus, set_account_status)
            }
            "CloseAccount" => writes!(self, call, request, CloseAccount, close_account),
            "Post" => writes!(self, call, request, Post, post),
            "PostAll" => writes!(self, call, request, PostAll, post_all),
            "PlaceHold" => writes!(self, call, request, PlaceHold, place_hold),
            "CaptureHold" => writes!(self, call, request, CaptureHold, capture_hold),
            "ReleaseHold" => writes!(self, call, request, ReleaseHold, release_hold),
            "ExtendHold" => writes!(self, call, request, ExtendHold, extend_hold),
            "RunProof" => writes!(self, call, request, RunProof, run_proof),
            "GetBalance" => reads!(self, call, request, GetBalance, get_balance),
            "GetBalances" => reads!(self, call, request, GetBalances, get_balances),
            "GetBalanceAt" => reads!(self, call, request, GetBalanceAt, get_balance_at),
            "ListAccounts" => reads!(self, call, request, ListAccounts, list_accounts),
            "ListLines" => reads!(self, call, request, ListLines, list_lines),
            "GetJournal" => reads!(self, call, request, GetJournal, get_journal),
            "GetProof" => reads!(self, call, request, GetProof, get_proof),
            "GetDay" => reads!(self, call, request, GetDay, get_day),
            "ListDays" => reads!(self, call, request, ListDays, list_days),
            "ExportDay" => reads!(self, call, request, ExportDay, export_day),
            other => panic!("no operation {other}"),
        }
    }
}

/// Makes situations several at once.
#[derive(Default)]
struct Database {
    ready: Ready,
}

impl Database {
    fn take(&self, given: &str) -> Option<World> {
        self.ready.lock().unwrap().get_mut(given)?.pop()
    }

    /// Makes several situations on threads of their own, since the changes of a situation
    /// cannot move between threads. Keeps all but the one that is answered.
    fn make(&self, given: &str) -> World {
        let handle = tokio::runtime::Handle::current();
        let mut made: Vec<World> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..AHEAD)
                .map(|_| scope.spawn(|| handle.block_on(World::sample_situation(given))))
                .collect();
            threads.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let first = made.pop().unwrap();
        let mut ready = self.ready.lock().unwrap();
        ready.entry(given.to_owned()).or_default().extend(made);
        first
    }
}

impl Bench for Database {
    type Door = Real;

    async fn stage(&self, given: &str) -> Real {
        let world = self
            .take(given)
            .unwrap_or_else(|| tokio::task::block_in_place(|| self.make(given)));
        let before = world.effects().await;
        Real {
            world: Some(world),
            before,
            changed: AtomicBool::new(false),
            given: given.to_owned(),
            ready: Arc::clone(&self.ready),
        }
    }

    async fn effects(&self, door: &Real) -> usize {
        door.world().effects().await - door.before
    }
}

// Verifies: LED-011, LED-013, LED-035.
#[tokio::test(flavor = "multi_thread")]
async fn the_ledger_passes_the_checks_of_its_interface() {
    let bench = Database::default();
    let findings = Box::pin(ledger::suite::run(&bench)).await;
    assert_eq!(findings, Vec::<String>::new());
}
