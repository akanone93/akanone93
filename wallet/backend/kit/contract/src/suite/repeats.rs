// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a key promises: one effect, the first answer, and nothing for anybody else.

use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::Poll;

use serde_json::Value;

use super::{Bench, ask_for, call_of, code_of, ending, request_of};
use crate::samples::Case;
use crate::testing::Ask;
use crate::wire::member;
use crate::{Access, Body, Call, Door, Operation};

/// One request that is answered, with its caller.
struct Good<'a> {
    operation: &'static Operation,
    case: &'a Case,
    ask: Ask,
    call: Call,
}

impl<'a> Good<'a> {
    fn of(operation: &'static Operation, case: &'a Case) -> Result<Self, String> {
        let ask = ask_for(operation, case)?;
        let call = call_of(&ask)?;
        Ok(Self {
            operation,
            case,
            ask,
            call,
        })
    }

    fn request(&self) -> Body {
        Body::new(request_of(self.case))
    }
}

/// Checks an operation that changes something.
pub(super) async fn check<B: Bench>(
    bench: &B,
    table: &'static [Operation],
    operation: &'static Operation,
    cases: &[Case],
) -> Vec<String> {
    let answered = |c: &&Case| c.operation == operation.name && c.answer.is_some();
    let Some(case) = cases.iter().find(answered) else {
        return Vec::new();
    };
    let good = match Good::of(operation, case) {
        Ok(good) => good,
        Err(fault) => return vec![fault],
    };
    let mut findings = Vec::new();
    findings.extend(again(bench, &good, cases).await.err());
    findings.extend(together(bench, &good).await.err());
    if let Some(call) = another_caller(&good) {
        let what = "the key of another caller";
        let other = (operation, call, request_of(case));
        findings.extend(alone(bench, &good, other, what).await.err());
    }
    if let Some((other, case)) = another_operation(table, &good, cases) {
        let what = "the key of another operation";
        let call = ask_for(other, case).and_then(|ask| call_of(&ask));
        match call {
            Ok(call) => {
                let other = (other, call, request_of(case));
                findings.extend(alone(bench, &good, other, what).await.err());
            }
            Err(fault) => findings.push(fault),
        }
    }
    findings
}

/// A repeat gets the first answer and has no second effect; other content is refused.
async fn again<B: Bench>(bench: &B, good: &Good<'_>, cases: &[Case]) -> Result<(), String> {
    let name = good.operation.name;
    let door = bench.stage(&good.case.given).await;
    let first = door.call(&good.call, name, good.request()).await;
    let effects = bench.effects(&door).await;
    if effects == 0 {
        return Err("the bench reports no effect of an answered change".to_owned());
    }
    let second = door.call(&good.call, name, good.request()).await;
    if !matches!((&first, &second), (Ok(a), Ok(b)) if a == b) {
        return Err("a repeat does not get the first answer".to_owned());
    }
    if bench.effects(&door).await != effects {
        return Err("a repeat is carried out again".to_owned());
    }
    let content = request_of(good.case);
    // Each part of a file is a request of its own under the same key.
    let place = |request: &Value| {
        let part = member(request, good.operation.part);
        part.and_then(|part| part.get("position").cloned())
    };
    let of = |case: &&Case| case.operation == name;
    let mut others = cases.iter().filter(of).map(request_of);
    let other = others.find(|r| *r != content && place(r) == place(&content));
    let other = other.ok_or("needs a second sample with another request")?;
    let outcome = door.call(&good.call, name, Body::new(other)).await;
    if code_of(&outcome) != "WLT-0007" {
        let ending = ending(&outcome);
        return Err(format!(
            "the key with other content: {ending} instead of WLT-0007"
        ));
    }
    Ok(())
}

/// Two at the same time have one effect. The second gets the same answer or is asked to wait.
async fn together<B: Bench>(bench: &B, good: &Good<'_>) -> Result<(), String> {
    let name = good.operation.name;
    let alone = bench.stage(&good.case.given).await;
    let _ = alone.call(&good.call, name, good.request()).await;
    let door = bench.stage(&good.case.given).await;
    let (first, second) = both(
        door.call(&good.call, name, good.request()),
        door.call(&good.call, name, good.request()),
    )
    .await;
    if bench.effects(&door).await != bench.effects(&alone).await {
        return Err("two at the same time are both carried out".to_owned());
    }
    match (&first, &second) {
        (Ok(a), Ok(b)) if a == b => Ok(()),
        (Ok(_), other) | (other, Ok(_)) if code_of(other) == "WLT-0008" => Ok(()),
        _ => Err("two at the same time do not get one answer".to_owned()),
    }
}

/// The same key somewhere else is a key of its own: the stored answer is not given out, and the
/// request is not refused because of it.
async fn alone<B: Bench>(
    bench: &B,
    good: &Good<'_>,
    (operation, call, request): (&'static Operation, Call, Value),
    what: &str,
) -> Result<(), String> {
    let door = bench.stage(&good.case.given).await;
    let _ = door
        .call(&good.call, good.operation.name, good.request())
        .await;
    let effects = bench.effects(&door).await;
    let outcome = door.call(&call, operation.name, Body::new(request)).await;
    if outcome.is_ok() && bench.effects(&door).await == effects {
        return Err(format!("{what} gets the stored answer"));
    }
    if ["WLT-0007", "WLT-0008"].contains(&code_of(&outcome).as_str()) {
        return Err(format!("{what} is refused because of the first"));
    }
    Ok(())
}

/// Another caller of the same operation: of the same kind if there can be one, or of another.
fn another_caller(good: &Good<'_>) -> Option<Call> {
    let caller = good.ask.caller();
    let own = |access: &&Access| access.caller == caller;
    let access = good.operation.access.iter().find(own)?;
    let same_kind = if let [_, module, ..] = access.modules {
        Some(good.ask.clone().from_module(*module))
    } else if caller == crate::Caller::System || caller == crate::Caller::Public {
        None
    } else {
        Some(good.ask.clone().another())
    };
    let other_kind = || {
        let mut others = good.operation.access.iter().filter(|a| a.caller != caller);
        others.next().map(|access| Ask::by(good.operation, access))
    };
    same_kind.or_else(other_kind)?.call()
}

/// Another operation that the same kind of caller can ask for a change in the same situation.
fn another_operation<'c>(
    table: &'static [Operation],
    good: &Good<'_>,
    cases: &'c [Case],
) -> Option<(&'static Operation, &'c Case)> {
    let mut others = table
        .iter()
        .filter(|o| o.changes() && o.name != good.operation.name);
    others.find_map(|operation| {
        let fits = |case: &&Case| {
            let caller = ask_for(operation, case).map(|ask| ask.caller());
            case.operation == operation.name
                && case.answer.is_some()
                && case.given == good.case.given
                && caller == Ok(good.ask.caller())
        };
        cases.iter().find(fits).map(|case| (operation, case))
    })
}

/// Drives two calls side by side, so that the second begins before the first has ended.
async fn both<A, B>(first: impl Future<Output = A>, second: impl Future<Output = B>) -> (A, B) {
    let (mut first, mut second) = (pin!(first), pin!(second));
    let (mut one, mut two) = (None, None);
    poll_fn(|context| {
        if one.is_none()
            && let Poll::Ready(done) = first.as_mut().poll(context)
        {
            one = Some(done);
        }
        if two.is_none()
            && let Poll::Ready(done) = second.as_mut().poll(context)
        {
            two = Some(done);
        }
        match (one.take(), two.take()) {
            (Some(a), Some(b)) => Poll::Ready((a, b)),
            (a, b) => {
                (one, two) = (a, b);
                Poll::Pending
            }
        }
    })
    .await
}
