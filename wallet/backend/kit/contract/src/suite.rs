// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The checks that every implementation of an interface passes, fake or real.
//!
//! The samples of a module, `cases.json`, name requests with their answers, refusals and unknown
//! results. For each sample the implementation is put into the situation that the sample names;
//! then the suite asks and compares. For each operation it also checks what holds everywhere:
//! callers and approvals, unknown fields, keys, repeats and their effects, two at the same time.

use core::future::Future;

use crate::refusal::registered;
use kit_errors::{Code, GeneralError};
use serde_json::Value;

use crate::samples::{Case, read};
use crate::testing::Ask;
use crate::{Body, Call, Caller, ContractError, Declared, Door, Halted, Operation, Wire};

mod callers;
mod compare;
mod coverage;
mod events;
mod repeats;
mod stops;

pub use events::events;
pub use stops::{Stopped, Stops, stops};

/// Puts an implementation into the situation of a sample.
pub trait Bench: Sync {
    /// The implementation, called by name.
    type Door: Door;

    /// A fresh implementation in this situation. The IDs of the samples exist in it, and those
    /// of a sample with `foreign` belong to somebody else; an empty text is the ordinary
    /// situation.
    fn stage(&self, given: &str) -> impl Future<Output = Self::Door> + Send;

    /// How many changes the implementation has carried out since it was staged: journals,
    /// messages or rows, whatever a second effect would add to. A repeat that is carried out
    /// again is seen only here.
    fn effects(&self, door: &Self::Door) -> impl Future<Output = usize> + Send;
}

/// Runs all checks and returns what was found; an empty list is a pass. `E` is the error
/// enumeration of the module. Each code of its document needs a variant, and each variant a
/// sample, except those that `elsewhere` names because no operation of the table gives them.
pub async fn run<B: Bench, E: ContractError>(
    bench: &B,
    table: &'static [Operation],
    cases: &str,
    elsewhere: &[Code],
) -> Vec<String> {
    let cases = match read(cases) {
        Ok(cases) => cases,
        Err(fault) => return vec![fault],
    };
    let mut findings = coverage::missing::<E>(table, &cases, elsewhere);
    for case in &cases {
        if let Err(finding) = sample(bench, table, case).await {
            findings.push(format!("{}: {finding}", case.name));
        }
    }
    for operation in table {
        let of = |c: &&Case| c.operation == operation.name;
        let own: Vec<&Case> = cases.iter().filter(of).collect();
        let Some(good) = own.iter().find(|c| c.answer.is_some()) else {
            continue;
        };
        let mut found = callers::check(bench, operation, good, &own).await;
        if operation.changes() {
            found.extend(repeats::check(bench, table, operation, &cases).await);
        }
        let named = found.into_iter();
        findings.extend(named.map(|finding| format!("{}: {finding}", operation.full_name)));
    }
    findings
}

/// The request of the sample with this name; nothing if there is none or if it cannot be read.
#[must_use]
pub fn request<O: Declared>(cases: &str, name: &str) -> Option<O::Request> {
    let cases = read(cases).ok()?;
    let own = |c: &&Case| c.operation == O::OPERATION.name && c.name == name;
    cases
        .iter()
        .find(own)
        .and_then(|case| O::Request::read(request_of(case)).ok())
}

/// Every sample of an operation whose request or answer does not fit its type. For samples that
/// stand ready before there is an implementation.
#[must_use]
pub fn forms<O: Declared>(cases: &str) -> Vec<String> {
    let cases = match read(cases) {
        Ok(cases) => cases,
        Err(fault) => return vec![fault],
    };
    let own = |c: &&Case| c.operation == O::OPERATION.name;
    let misfit = |case: &Case| {
        let request = O::Request::read(request_of(case)).err();
        let answer = case.answer.clone().and_then(|a| O::Answer::read(a).err());
        let misfit = request.or(answer)?;
        Some(format!("{}: {misfit:?}", case.name))
    };
    cases.iter().filter(own).filter_map(misfit).collect()
}

/// The caller of a sample, with the approval that the sample names.
fn ask_for(operation: &'static Operation, case: &Case) -> Result<Ask, String> {
    let caller = match case.caller.as_deref() {
        Some(word) => Caller::named(word),
        None => operation.access.first().map(|access| access.caller),
    };
    let ask = caller.and_then(|caller| Ask::new(operation, caller));
    let ask = ask.ok_or("the declaration does not name this caller")?;
    Ok(match case.approval() {
        Some(approval) => ask.showing(&approval),
        None => ask,
    })
}

fn call_of(ask: &Ask) -> Result<Call, String> {
    let call = ask.call();
    call.ok_or_else(|| format!("no call can be built for {}", ask.caller().word()))
}

fn request_of(case: &Case) -> Value {
    let request = case.request.clone();
    request.unwrap_or_else(|| Value::Object(crate::Object::new()))
}

/// The code with which a call ends; empty for an answer.
fn code_of(outcome: &Result<Body, Halted>) -> String {
    match outcome {
        Ok(_) => String::new(),
        Err(Halted::Refused(refused)) => refused.failure.code().to_string(),
        Err(Halted::Unknown(unresolved)) => unresolved.code().to_string(),
    }
}

/// The same for a finding.
fn ending(outcome: &Result<Body, Halted>) -> String {
    match outcome {
        Ok(_) => "an answer".to_owned(),
        Err(Halted::Refused(refused)) => refused.failure.code().to_string(),
        Err(Halted::Unknown(unresolved)) => format!("unknown, {}", unresolved.code()),
    }
}

async fn sample<B: Bench>(
    bench: &B,
    table: &'static [Operation],
    case: &Case,
) -> Result<(), String> {
    let operation = Operation::find(table, &case.operation).map_err(|_| "no such operation")?;
    let call = call_of(&ask_for(operation, case)?)?;
    let door = bench.stage(&case.given).await;
    let request = Body::new(request_of(case));
    let outcome = door.call(&call, &case.operation, request).await;
    if let (Some(wanted), Ok(given)) = (&case.answer, &outcome) {
        return compare::same(wanted, given.clone().into_value(), &case.varies);
    }
    if let (Some(wanted), Err(Halted::Refused(refused))) = (&case.refusal, &outcome) {
        let code = refused.failure.code().to_string();
        // An alarm leaves as the general refusal, so that the caller learns no check.
        let alarm = registered(&wanted.code).filter(|code| code.is_alarm());
        let shown = alarm.map_or_else(
            || wanted.code.clone(),
            |_| crate::registry::code(&GeneralError::ApprovalRequired).to_string(),
        );
        if code != shown {
            return Err(format!("refused with {code} instead of {shown}"));
        }
        if refused.details != wanted.values {
            return Err(format!("the values of {code} differ"));
        }
        return Ok(());
    }
    if let (Some(wanted), Err(Halted::Unknown(unresolved))) = (&case.unknown, &outcome) {
        let same = unresolved.code().to_string() == wanted.code
            && wanted.to_read() == Some(unresolved.to_read());
        return if same {
            Ok(())
        } else {
            Err("code, movement or record of the unknown result differ".to_owned())
        };
    }
    let wanted = match (&case.refusal, &case.unknown) {
        (Some(refusal), _) => refusal.code.clone(),
        (None, Some(unknown)) => format!("unknown, {}", unknown.code),
        (None, None) => "an answer".to_owned(),
    };
    Err(format!("{} instead of {wanted}", ending(&outcome)))
}
