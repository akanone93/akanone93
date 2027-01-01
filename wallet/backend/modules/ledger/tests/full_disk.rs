// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The disk of the database is full (fault F-08). A program of its own: the whole server stops.
#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a failed step stops the test, which says what it met"
)]

use std::sync::Arc;

use kit_contract::Code;
use kit_db::{Cause, Context, Database};
use kit_ids::{BusinessDate, BusinessZone, ClosingTime, LedgerAccountId, MovementId};
use kit_ids::{SystemClock, SystemRandom};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use ledger::{
    Chart, Fault, Ledger, LedgerPosting, LedgerPostingLine, LedgerProofKind, LedgerProofResult,
    LedgerSide, OpenAccountRequest, PostRequest, Settings,
};

const UNITS: i64 = 700;
/// So many bookings that the space which the server has kept for itself runs out as well.
const MOST: usize = 40_000;

struct Books {
    db: TestDb,
    database: Database,
    ledger: Ledger,
    accounts: Vec<LedgerAccountId>,
}

fn word(text: &str) -> Code {
    Code::parse(text).unwrap()
}

impl Books {
    async fn new() -> Self {
        let db = TestDb::small(ledger::MIGRATIONS).await;
        let database = db.open("engine", kit_testdb::LIMITS);
        let settings = Settings::new(
            Chart::standard(),
            BusinessZone::parse("Etc/UTC").unwrap(),
            ClosingTime::parse("00:00").unwrap(),
        );
        let ledger = Ledger::new(
            Arc::new(SystemClock),
            Arc::new(SystemRandom),
            Arc::new(Arc::new(settings)),
            Arc::new(ledger::EventOutbox),
        );
        let today = db.ask("SELECT (now() AT TIME ZONE 'Etc/UTC')::date");
        let today = BusinessDate::parse(today.trim()).unwrap();
        let mut books = Self {
            db,
            database,
            ledger,
            accounts: Vec::new(),
        };
        let ledger = &books.ledger;
        let cause = Cause::operation("ledger.Test");
        let mut context = books.context();
        let opened = context.transaction(cause, async |tx| {
            while ledger.turn_day(tx, today).await?.is_some() {}
            let mut accounts = Vec::new();
            for code in ["1000", "4000"] {
                let request = OpenAccountRequest {
                    code: word(code),
                    currency: Currency::parse("ETB").unwrap(),
                    owner_ref: None,
                    policy: None,
                    overdraft_limit: None,
                    busy: false,
                };
                accounts.push(ledger.open_account(tx, &request).await?.account.id);
            }
            Ok::<_, Fault>(accounts)
        });
        books.accounts = Box::pin(opened).await.unwrap();
        books
    }

    fn context(&self) -> Context {
        kit_testdb::context(&self.database, "movement")
    }

    fn posting(&self, key: usize) -> PostRequest {
        let line = |account: Option<&LedgerAccountId>, side| LedgerPostingLine {
            account_id: *account.unwrap(),
            side,
            amount: Money::new(Currency::parse("ETB").unwrap(), UNITS),
        };
        let posting = LedgerPosting {
            source_key: word(&format!("full{key}")),
            movement_id: MovementId::new(&SystemClock, &SystemRandom),
            rule: word("transfer:1"),
            kind: word("transfer"),
            reverses: None,
            business_date: None,
            value_date: None,
            lines: vec![
                line(self.accounts.first(), LedgerSide::Debit),
                line(self.accounts.last(), LedgerSide::Credit),
            ],
            captures: Vec::new(),
        };
        PostRequest { posting }
    }

    async fn post(&self, request: &PostRequest) -> Result<(), Fault> {
        let (mut context, ledger) = (self.context(), &self.ledger);
        let cause = Cause::operation("ledger.Test");
        let posted =
            context.transaction(cause, async |tx| ledger.post(tx, request).await.map(|_| ()));
        Box::pin(posted).await
    }

    fn number(&self, question: &str) -> usize {
        self.db.ask(question).trim().parse().unwrap()
    }
}

/// The journals with both of their lines, and all journals.
const WHOLE: &str = "SELECT count(*) FROM ledger.journal AS j WHERE (SELECT count(*) = 2 \
    AND sum(CASE l.side WHEN 'debit' THEN l.amount ELSE -l.amount END) = 0 \
    FROM ledger.line AS l WHERE l.journal_id = j.id)";
const ALL: &str = "SELECT count(*) FROM ledger.journal";
/// Needs more of the log of the server than it has set aside, so that the server itself stops.
const LOG: &str = "SELECT pg_logical_emit_message(false, 'test', repeat('x', 200000000))";

// Verifies: LED-011, LED-013 (F); fault F-08.
#[tokio::test(flavor = "multi_thread")]
async fn a_full_disk_leaves_no_half_journal_and_the_service_returns_with_the_space() {
    let books = Books::new().await;
    for key in 0..5 {
        books.post(&books.posting(key)).await.unwrap();
    }
    let mut confirmed = 5;
    for log_too in [false, true] {
        books.db.fill_disk();
        let stopped = loop {
            let request = books.posting(confirmed);
            match books.post(&request).await {
                Ok(()) => confirmed += 1,
                Err(fault) => {
                    println!("after {confirmed} bookings: {fault:?}");
                    break request;
                }
            }
            assert!(confirmed < MOST, "the disk never was full");
        };
        if log_too {
            assert!(books.db.psql("postgres", &[LOG]).is_err());
        }
        // More calls meet the same disk: each is refused, and none of them waits for ever.
        let mut open = vec![stopped];
        for n in 1..=5 {
            let request = books.posting(confirmed + n);
            let refused = books.post(&request).await;
            assert!(refused.is_err(), "{refused:?}");
            open.push(request);
        }
        books.db.free_disk();
        // What was confirmed is there, and nothing is there by half.
        let all = books.number(ALL);
        assert_eq!(books.number(WHOLE), all);
        assert!((confirmed..=confirmed + open.len()).contains(&all), "{all}");
        // The same calls under the same keys are carried out now, each once.
        for request in &open {
            let mut done = books.post(request).await;
            // Connections from before the stop are found broken once each.
            for _ in 0..kit_testdb::LIMITS.connections {
                if done.is_ok() {
                    break;
                }
                done = books.post(request).await;
            }
            done.unwrap();
        }
        confirmed += open.len();
        assert_eq!(
            (books.number(ALL), books.number(WHOLE)),
            (confirmed, confirmed)
        );
    }
    let (mut context, ledger) = (books.context(), &books.ledger);
    let cause = Cause::operation("ledger.Test");
    let started = context.transaction(cause, async |tx| {
        ledger
            .start_proof(tx, LedgerProofKind::Full, None, None)
            .await
    });
    let number = Box::pin(started).await.unwrap();
    let proof = Box::pin(ledger.check_proof(&mut context, number)).await;
    let proof = proof.unwrap();
    assert_eq!(proof.result, LedgerProofResult::Succeeded, "{proof:?}");
}
