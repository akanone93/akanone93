// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Asking the watch, keeping what it orders and confirming it.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use kit_db::{Cause, Context, Database, DbError, Owner};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{SystemClock, SystemRandom};
use kit_request::{Home, Part};
use proofs::Instant;
use serde_json::Value;
use wallet_receiver::{LiftSigned, Served};

use super::{Orders, now};
use crate::client::{Request, Target, call};
use crate::part::{context, hex};
use crate::tls::CertificateSource;

/// How often the watch is asked (watch.md §4.7).
const EVERY: Duration = Duration::from_secs(1);
/// The longest wait for one answer.
const ASK: Duration = Duration::from_secs(2);
/// The service of the watch that serves orders.
const SERVICE: &str = "wallet.watch.v1.Orders";

type Row = (
    i64,
    String,
    i64,
    Option<i64>,
    Option<String>,
    Option<Vec<u8>>,
    Option<String>,
    Option<Vec<u8>>,
);

kit_db::shared_queries! {
    list = order_checks;
    write KeepOrder = "queries/keep_order.sql": (
        i64, &'a str, i64, Option<i64>, Option<&'a str>, Option<&'a [u8]>, Option<&'a str>,
        Option<&'a [u8]>
    ) -> ();
    read KeptOrders = "queries/kept_orders.sql": () -> (
        i64, String, i64, Option<i64>, Option<String>, Option<Vec<u8>>, Option<String>,
        Option<Vec<u8>>
    );
    write KeepHeard = "queries/keep_heard.sql": (i64) -> ();
    read Heard = "queries/heard.sql": () -> (i64);
}

fn kept(row: Row) -> Option<(Served, Instant)> {
    let (_, statement, taken, of, first, first_signature, second, second_signature) = row;
    let lift = match of {
        Some(of) => Some(LiftSigned {
            of: u64::try_from(of).ok()?,
            signers: [(first?, first_signature?), (second?, second_signature?)],
        }),
        None => None,
    };
    let at = Instant::from_millis(u64::try_from(taken).ok()?).ok()?;
    Some((Served { statement, lift }, at))
}

fn signature(value: &Value, name: &str) -> Option<Vec<u8>> {
    hex(value.get(name)?.as_str()?)
}

fn served(value: &Value) -> Option<Served> {
    let text = |name: &str| value.get(name)?.as_str().map(str::to_owned);
    let lift = match value.get("of") {
        Some(of) => Some(LiftSigned {
            of: of.as_u64()?,
            signers: [
                (text("first")?, signature(value, "firstSignature")?),
                (text("second")?, signature(value, "secondSignature")?),
            ],
        }),
        None => None,
    };
    Some(Served {
        statement: text("statement")?,
        lift,
    })
}

/// The answer of the watch: its last number and the orders.
fn answer(body: &[u8]) -> Option<(u64, Vec<Served>)> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let last = value.get("last")?.as_u64()?;
    let orders = value.get("orders")?.as_array()?;
    Some((last, orders.iter().map(served).collect::<Option<_>>()?))
}

/// Where the reader of orders works.
pub(crate) struct Reader<M> {
    pub(crate) orders: Arc<Orders>,
    pub(crate) module: std::marker::PhantomData<M>,
    pub(crate) database: Database,
    pub(crate) home: Home,
    pub(crate) source: Arc<dyn CertificateSource>,
    /// Without it, only what was kept is obeyed.
    pub(crate) watch: Option<SocketAddr>,
    pub(crate) boundaries: Boundaries,
}

impl<M: Owner> Reader<M> {
    fn context(&self) -> Option<Context> {
        context(&self.database, &SystemRandom, "program")
    }

    /// Takes up what was kept before the program started.
    async fn replay(&self) -> Option<()> {
        let mut ctx = self.context()?;
        let (rows, named) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let rows = rx.all::<KeptOrders<M>>(()).await?;
                    let named = rx.optional::<Heard<M>>(()).await?;
                    Ok::<_, DbError>((rows, named))
                })
            })
            .await
            .ok()?;
        // A kept order that is not obeyed again is missing, and then everything is held.
        let highest = rows
            .iter()
            .filter_map(|row| u64::try_from(row.0).ok())
            .max();
        for row in rows {
            let (served, at) = kept(row)?;
            self.orders.obey(&served, at);
        }
        if let Some((named,)) = named {
            let start = Instant::from_millis(0).ok()?;
            let named = u64::try_from(named).ok()?.max(highest.unwrap_or(0));
            self.orders.heard(named, start, false);
        }
        Some(())
    }

    async fn post(&self, operation: &str, body: &str) -> Option<Vec<u8>> {
        let target = Target {
            part: Part::Shared("watch"),
            address: self.watch?,
            service: SERVICE,
            boundaries: self.boundaries.clone(),
        };
        let request = Request {
            operation,
            module: None,
            purpose: "",
            body: body.as_bytes(),
            time: ASK,
            headers: &[],
        };
        let time = Arc::new(SystemClock);
        let answer = call(self.source.clone(), self.home, &target, request, time).await;
        let answer = answer.ok().filter(|answer| answer.status == 200)?;
        Some(answer.body)
    }

    async fn keep(&self, n: u64, served: &Served, at: Instant) -> Option<()> {
        let n = i64::try_from(n).ok()?;
        let taken = i64::try_from(at.as_millis()).ok()?;
        let lift = served.lift.as_ref();
        let of = lift.and_then(|lift| i64::try_from(lift.of).ok());
        let [first, second] = match lift {
            Some(lift) => lift.signers.each_ref().map(Some),
            None => [None, None],
        };
        let statement = served.statement.clone();
        let first = first.cloned();
        let second = second.cloned();
        let mut ctx = self.context()?;
        self.boundaries.step_boundary(Boundary::new(
            "program.Orders",
            "keep",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("kit.KeepOrder"), |tx| {
            let (statement, first, second) = (statement.clone(), first.clone(), second.clone());
            Box::pin(async move {
                tx.run::<KeepOrder<M>>((
                    n,
                    &statement,
                    taken,
                    of,
                    first.as_ref().map(|one| one.0.as_str()),
                    first.as_ref().map(|one| one.1.as_slice()),
                    second.as_ref().map(|one| one.0.as_str()),
                    second.as_ref().map(|one| one.1.as_slice()),
                ))
                .await
            })
        })
        .await
        .ok()
        .map(drop)
    }

    async fn keep_heard(&self, last: u64) -> Option<()> {
        let last = i64::try_from(last).ok()?;
        let mut ctx = self.context()?;
        self.boundaries.step_boundary(Boundary::new(
            "program.Orders",
            "heard",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("kit.KeepHeard"), |tx| {
            Box::pin(async move { tx.run::<KeepHeard<M>>((last,)).await })
        })
        .await
        .ok()
        .map(drop)
    }

    /// Asks once, obeys, keeps and confirms. `confirmed` is the number up to which every order
    /// is kept and the watch knows it.
    async fn round(&self, confirmed: &mut u64) -> Option<()> {
        let body = format!("{{\"after\":{confirmed}}}");
        let (last, orders) = answer(&self.post("Orders", &body).await?)?;
        let at = now()?;
        let mut complete = true;
        for served in &orders {
            // Obeyed first: keeping may fail, and then the order is asked for again.
            let Some(n) = self.orders.obey(served, at) else {
                complete = false;
                continue;
            };
            let done = async {
                self.keep(n, served, at).await?;
                self.boundaries.step_boundary(Boundary::new(
                    "program.Orders",
                    "confirm",
                    Moment::BeforeSending,
                ));
                self.post("Confirm", &format!("{{\"n\":{n}}}")).await
            };
            complete &= done.await.is_some();
            if complete && confirmed.checked_add(1) == Some(n) {
                *confirmed = n;
            }
        }
        self.keep_heard(last).await?;
        self.orders.heard(last, at, true);
        Some(())
    }

    /// Runs until the task is dropped. An answer that cannot be had changes nothing.
    pub(crate) async fn follow(self) {
        while self.replay().await.is_none() {
            tokio::time::sleep(EVERY).await;
        }
        let mut confirmed = 0;
        loop {
            self.round(&mut confirmed).await;
            tokio::time::sleep(EVERY).await;
        }
    }
}
