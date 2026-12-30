// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program ends at each step boundary of each change, and once more while the same request
//! is carried out again (`VER-051`, `VER-053`). Whoever asks again with the same key gets the
//! answer that a run without a stop gives, with the same effects.

use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::Poll;
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::{Bench, ask_for, call_of, compare, ending, request_of};
use crate::samples::{Case, read};
use crate::{Body, Call, Door, Halted, Operation};

/// No change has as many boundaries; a run that never ends is a finding.
const MOST: u32 = 60;

/// An implementation that can be stopped.
pub trait Stops: Bench {
    /// Ends the program at the `nth` boundary from now on, once; 0 for never.
    fn stop_at(&self, door: &Self::Door, nth: u32);

    /// The program starts again: the time of what the ended one held is over.
    fn restart(&self, door: &Self::Door) -> impl Future<Output = ()> + Send;
}

/// What the stops have shown.
#[derive(Debug, Default)]
pub struct Stopped {
    /// What was wrong; empty is a pass.
    pub findings: Vec<String>,
    /// How many stops there were, over all changes.
    pub stops: u32,
    /// Changes in which no boundary was reached, so that nothing was tested.
    pub untouched: Vec<&'static str>,
}

/// Stops every change at each of its boundaries, with its first sample that has an answer.
pub async fn stops<B: Stops>(bench: &B, table: &'static [Operation], cases: &str) -> Stopped {
    let mut stopped = Stopped::default();
    let cases = match read(cases) {
        Ok(cases) => cases,
        Err(fault) => {
            stopped.findings.push(fault);
            return stopped;
        }
    };
    for operation in table.iter().filter(|operation| operation.changes()) {
        let mut reached = 0_u32;
        let own = |case: &&Case| case.operation == operation.name && case.answer.is_some();
        if let Some(case) = cases.iter().find(own) {
            match change(bench, operation, case).await {
                Ok(count) => reached = reached.saturating_add(count),
                Err(finding) => stopped.findings.push(format!("{}: {finding}", case.name)),
            }
        }
        stopped.stops = stopped.stops.saturating_add(reached);
        if reached == 0 {
            stopped.untouched.push(operation.full_name);
        }
    }
    stopped
}

/// The number of boundaries of this change.
async fn change<B: Stops>(
    bench: &B,
    operation: &'static Operation,
    case: &Case,
) -> Result<u32, String> {
    let call = call_of(&ask_for(operation, case)?)?;
    let clean = bench.stage(&case.given).await;
    let request = || Body::new(request_of(case));
    let answer = clean.call(&call, operation.name, request()).await;
    fits(case, answer)?;
    let effects = bench.effects(&clean).await;
    drop(clean);
    for nth in 1..=MOST {
        let door = bench.stage(&case.given).await;
        bench.stop_at(&door, nth);
        let first = until_stopped(door.call(&call, operation.name, request())).await;
        bench.stop_at(&door, 0);
        if first.is_some() {
            return Ok(nth.saturating_sub(1));
        }
        again(bench, &door, &call, operation, case)
            .await
            .map_err(|finding| format!("after a stop at boundary {nth}, {finding}"))?;
        let seen = bench.effects(&door).await;
        if seen != effects {
            return Err(format!(
                "after a stop at boundary {nth}, {seen} effects instead of {effects}"
            ));
        }
    }
    Err(format!("more than {MOST} boundaries"))
}

/// Asks again until nothing stops it, with a second stop on the way.
async fn again<B: Stops>(
    bench: &B,
    door: &B::Door,
    call: &Call,
    operation: &'static Operation,
    case: &Case,
) -> Result<(), String> {
    bench.restart(door).await;
    bench.stop_at(door, 1);
    let request = || Body::new(request_of(case));
    let second = until_stopped(door.call(call, operation.name, request())).await;
    bench.stop_at(door, 0);
    if second.is_none() {
        bench.restart(door).await;
    }
    let last = door.call(call, operation.name, request()).await;
    fits(case, last)
}

fn fits(case: &Case, outcome: Result<Body, Halted>) -> Result<(), String> {
    match (&case.answer, outcome) {
        (Some(wanted), Ok(given)) => compare::same(wanted, given.into_value(), &case.varies),
        (_, other) => Err(format!("{} instead of an answer", ending(&other))),
    }
}

/// Nothing where the work ended at a boundary; all it held is dropped with it.
async fn until_stopped<T>(work: impl Future<Output = T>) -> Option<T> {
    let mut work = pin!(work);
    poll_fn(
        |cx| match catch_unwind(AssertUnwindSafe(|| work.as_mut().poll(cx))) {
            Ok(Poll::Ready(done)) => Poll::Ready(Some(done)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(_) => Poll::Ready(None),
        },
    )
    .await
}
