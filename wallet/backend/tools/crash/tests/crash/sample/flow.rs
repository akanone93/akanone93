// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sample flow: an outbound payment that checks a PIN, holds the money, has the request
//! signed and permitted, records it, sends it, stores the answer and delivers its event. Every
//! boundary is registered. A variant has one fault, which the crash test has to find.

use std::fmt::Write;
use std::sync::Arc;

use kit_flow::{Boundaries, Boundary, Moment};
use tokio_postgres::{Client, NoTls};

use crate::judge::Line;

pub(crate) const KEY: &str = "k1";
pub(crate) const AMOUNT: i64 = 300;

/// The faults that are planted, one in each variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    None,
    EffectBeforeRecord,
    RecordWithoutEffect,
    RepeatWithNewNumber,
    ForgottenRelease,
    WrongOrderAfterRecovery,
    LostAnswerAsRefusal,
}

impl Fault {
    pub(crate) const PLANTED: [Self; 6] = [
        Self::EffectBeforeRecord,
        Self::RecordWithoutEffect,
        Self::RepeatWithNewNumber,
        Self::ForgottenRelease,
        Self::WrongOrderAfterRecovery,
        Self::LostAnswerAsRefusal,
    ];

    pub(crate) fn of(name: &str) -> Self {
        let all = Self::PLANTED.into_iter();
        all.chain([Self::None])
            .find(|fault| format!("{fault:?}") == name)
            .unwrap()
    }
}

const fn at(step: &'static str, moment: Moment) -> Boundary {
    Boundary::new("sample.Pay", step, moment)
}

const PIN_ASKED: Boundary = at("pin", Moment::BeforeSending);
const PIN_ANSWERED: Boundary = at("pin", Moment::AfterSending);
const HOLD_BEFORE: Boundary = at("hold", Moment::BeforeChange);
const HOLD_AFTER: Boundary = at("hold", Moment::AfterChange);
const PERMIT_BEFORE: Boundary = at("permit", Moment::BeforePermit);
const PERMIT_AFTER: Boundary = at("permit", Moment::AfterPermit);
const RECORD_BEFORE: Boundary = at("record", Moment::BeforeChange);
const RECORD_AFTER: Boundary = at("record", Moment::AfterChange);
const SEND_BEFORE: Boundary = at("send", Moment::BeforeSending);
const SEND_AFTER: Boundary = at("send", Moment::AfterSending);
const ANSWER: Boundary = at("answer", Moment::BeforeStoring);
const SETTLE_BEFORE: Boundary = at("settle", Moment::BeforeChange);
const SETTLE_AFTER: Boundary = at("settle", Moment::AfterChange);
const EVENT_BEFORE: Boundary = at("event", Moment::BeforeEvent);
const EVENT_AFTER: Boundary = at("event", Moment::AfterEvent);
const TOLD_BEFORE: Boundary = at("told", Moment::BeforeChange);
const TOLD_AFTER: Boundary = at("told", Moment::AfterChange);
const RELEASE_BEFORE: Boundary = at("release", Moment::BeforeChange);
const RELEASE_AFTER: Boundary = at("release", Moment::AfterChange);

/// Something did not answer. Nothing is known; the flow goes on later.
struct Lost;

struct Payment {
    line: Arc<Line>,
    boundaries: Boundaries,
    client: Client,
    fault: Fault,
    start: usize,
}

async fn connect(port: &str, database: &str) -> Option<Client> {
    let mut config = tokio_postgres::Config::new();
    config.host("127.0.0.1").port(port.parse().unwrap());
    config.user("postgres").dbname(database);
    let (client, connection) = config.connect(NoTls).await.ok()?;
    tokio::spawn(connection);
    Some(client)
}

impl Payment {
    fn ask(&self, request: &str) -> Result<String, Lost> {
        let answer = self.line.ask(&format!("do {request}"));
        match answer.strip_prefix("ok") {
            Some(rest) => Ok(rest.trim().to_owned()),
            None => Err(Lost),
        }
    }

    /// Statements of one transaction.
    async fn change(&self, statements: &str) -> Result<(), Lost> {
        let all = format!("BEGIN; {statements}; COMMIT");
        self.client.batch_execute(&all).await.map_err(|_| Lost)
    }

    /// The state, and whether the event was delivered.
    async fn read(&self) -> Result<Option<(String, bool)>, Lost> {
        let question = "SELECT state, told FROM sample.payment WHERE key = $1";
        let row = self.client.query_opt(question, &[&KEY]).await;
        Ok(row.map_err(|_| Lost)?.map(|row| (row.get(0), row.get(1))))
    }

    async fn hold(&self) -> Result<(), Lost> {
        self.boundaries.step_boundary(PIN_ASKED);
        self.ask("pin check")?;
        self.boundaries.step_boundary(PIN_ANSWERED);
        let statements = format!(
            "INSERT INTO sample.payment (key, amount, state, holding) \
             VALUES ('{KEY}', {AMOUNT}, 'received', true); \
             UPDATE sample.account SET held = held + {AMOUNT}; \
             INSERT INTO sample.step (key, state) VALUES ('{KEY}', 'received')"
        );
        self.boundaries.step_boundary(HOLD_BEFORE);
        self.change(&statements).await?;
        self.boundaries.step_boundary(HOLD_AFTER);
        Ok(())
    }

    fn permit(&self, number: &str) -> Result<(), Lost> {
        self.ask(&format!("keys sign {number} {AMOUNT}"))?;
        self.boundaries.step_boundary(PERMIT_BEFORE);
        self.ask(&format!("guard permit {number} {AMOUNT}"))?;
        self.boundaries.step_boundary(PERMIT_AFTER);
        Ok(())
    }

    /// Records the request, after its permit and before it leaves.
    async fn record(&self) -> Result<(), Lost> {
        let number = format!("n-{KEY}");
        self.permit(&number)?;
        if self.fault == Fault::EffectBeforeRecord {
            self.boundaries.step_boundary(SEND_BEFORE);
            self.ask(&format!("connector send {number} {AMOUNT}"))?;
            self.boundaries.step_boundary(SEND_AFTER);
        }
        let statements = format!(
            "UPDATE sample.payment SET state = 'recorded', number = '{number}' \
             WHERE key = '{KEY}'; \
             INSERT INTO sample.step (key, state) VALUES ('{KEY}', 'recorded')"
        );
        self.boundaries.step_boundary(RECORD_BEFORE);
        self.change(&statements).await?;
        self.boundaries.step_boundary(RECORD_AFTER);
        if self.fault == Fault::RecordWithoutEffect {
            self.settle(true).await?;
            self.send(&number)?;
        }
        Ok(())
    }

    fn send(&self, number: &str) -> Result<(), Lost> {
        self.boundaries.step_boundary(SEND_BEFORE);
        self.ask(&format!("connector send {number} {AMOUNT}"))?;
        self.boundaries.step_boundary(SEND_AFTER);
        Ok(())
    }

    /// The answer of the connector for a recorded request; it is sent first if the connector
    /// has never seen it.
    async fn dispatch(&self) -> Result<(), Lost> {
        let question = "SELECT number FROM sample.payment WHERE key = $1";
        let row = self.client.query_one(question, &[&KEY]).await;
        let mut number: String = row.map_err(|_| Lost)?.get(0);
        if self.fault == Fault::WrongOrderAfterRecovery && self.start > 0 {
            self.release().await?;
        }
        if self.fault == Fault::RepeatWithNewNumber && self.start > 0 {
            number = format!("{number}-{}", self.start);
            self.permit(&number)?;
            self.send(&number)?;
        }
        let status = format!("connector status {number}");
        let mut answer = self.ask(&status)?;
        if answer == "never" {
            self.send(&number)?;
            answer = self.ask(&status)?;
        }
        self.boundaries.step_boundary(ANSWER);
        self.settle(answer == "done").await
    }

    async fn release(&self) -> Result<(), Lost> {
        let statements = format!(
            "UPDATE sample.payment SET holding = false WHERE key = '{KEY}'; \
             UPDATE sample.account SET held = 0"
        );
        self.boundaries.step_boundary(RELEASE_BEFORE);
        self.change(&statements).await?;
        self.boundaries.step_boundary(RELEASE_AFTER);
        Ok(())
    }

    async fn settle(&self, done: bool) -> Result<(), Lost> {
        let forgets = self.fault == Fault::ForgottenRelease && !done && self.start > 0;
        let state = if done { "completed" } else { "failed" };
        let mut statements = format!(
            "UPDATE sample.payment SET state = '{state}', holding = {forgets} WHERE key = '{KEY}'; \
             UPDATE sample.account SET held = \
             (SELECT coalesce(sum(amount), 0) FROM sample.payment WHERE holding); \
             INSERT INTO sample.step (key, state) VALUES ('{KEY}', '{state}')"
        );
        if done {
            write!(
                statements,
                "; UPDATE sample.account SET balance = balance - {AMOUNT}; \
                 INSERT INTO sample.journal (key, amount) VALUES ('{KEY}', {AMOUNT})"
            )
            .unwrap();
        }
        self.boundaries.step_boundary(SETTLE_BEFORE);
        self.change(&statements).await?;
        self.boundaries.step_boundary(SETTLE_AFTER);
        Ok(())
    }

    /// Delivers the event of the final state, at least once, and records that.
    async fn tell(&self, state: &str) -> Result<(), Lost> {
        self.boundaries.step_boundary(EVENT_BEFORE);
        self.ask(&format!("events tell {KEY} {state}"))?;
        self.boundaries.step_boundary(EVENT_AFTER);
        let statements = format!("UPDATE sample.payment SET told = true WHERE key = '{KEY}'");
        self.boundaries.step_boundary(TOLD_BEFORE);
        self.change(&statements).await?;
        self.boundaries.step_boundary(TOLD_AFTER);
        Ok(())
    }

    /// Goes on from whatever is stored, until the flow has ended. A first request and a
    /// recovery are the same.
    async fn advance(&self) -> Result<(), Lost> {
        loop {
            match self.read().await? {
                None => self.hold().await?,
                Some((state, _)) if state == "received" => self.record().await?,
                Some((state, _)) if state == "recorded" => self.dispatch().await?,
                Some((state, false)) => self.tell(&state).await?,
                Some(_) => return Ok(()),
            }
        }
    }

    /// Whether the refusal of the fault `LostAnswerAsRefusal` was recorded.
    async fn gave_up(&self) -> bool {
        let recorded = matches!(self.read().await, Ok(Some((state, _))) if state == "recorded");
        self.fault == Fault::LostAnswerAsRefusal && recorded && self.settle(false).await.is_ok()
    }
}

/// The program of the sample flow: the ports, the database, the variant and which start it is.
pub(crate) async fn child(orders: &[&str]) {
    let [control, port, database, fault, start] = orders else {
        panic!("{orders:?}")
    };
    let line = Line::to(control);
    for _ in 0..5 {
        if let Some(client) = connect(port, database).await {
            let payment = Payment {
                line: line.clone(),
                boundaries: Boundaries::watched(line.clone()),
                client,
                fault: Fault::of(fault),
                start: start.parse().unwrap(),
            };
            if payment.advance().await.is_ok() {
                return;
            }
            // A wrong program takes the silence for a refusal.
            payment.gave_up().await;
        }
        line.ask("failed");
    }
    panic!("the flow did not end");
}
