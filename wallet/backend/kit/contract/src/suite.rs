// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The checks that every implementation of an interface passes, fake or real.
//!
//! The samples of a module, `cases.json`, name requests with their answers and refusals. For
//! each sample the implementation is put into the situation that the sample names; then the
//! suite asks and compares. For each operation it also checks what holds everywhere: callers,
//! unknown fields, keys and repeats.

use core::future::Future;
use std::collections::BTreeSet;

use kit_errors::Code;
use kit_ids::{Instant, PartyId, StaffId};
use serde_json::Value;

use crate::samples::{Case, read};
use crate::{Access, Call, Caller, ContractError, Door, Operation, Principal, Refused, UuidText};

mod events;

pub use events::events;

/// The person of every sample that a customer, agent, merchant, company or partner asks.
pub const PERSON: &str = "pty_01jv000000e00800000000000a";
/// The staff person of every sample that staff ask.
pub const STAFF: &str = "stf_01jv000000e00800000000000b";
/// The module of a sample that any module may ask.
pub const MODULE: &str = "movement";

/// A module that no declaration names.
const STRANGER: &str = "stranger";

const KEY: &str = "00000000-0000-4000-8000-000000000001";
/// Far enough away for every test, in milliseconds since 1970: the year 2100.
const DEADLINE: i64 = 4_102_444_800_000;

/// Puts an implementation into the situation of a sample.
pub trait Bench: Sync {
    /// The implementation, called by name.
    type Door: Door;

    /// A fresh implementation in this situation. The IDs of the samples exist in it; an empty
    /// text is the ordinary situation.
    fn stage(&self, given: &str) -> impl Future<Output = Self::Door> + Send;
}

/// Runs all checks and returns what was found; an empty list is a pass. `E` is the error
/// enumeration of the module: each of its codes needs a sample, except those that `elsewhere`
/// names because no operation of the table gives them.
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
    let mut findings = missing::<E>(table, &cases, elsewhere);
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
        for finding in general(bench, operation, good, &own).await {
            findings.push(format!("{}: {finding}", operation.full_name));
        }
    }
    findings
}

/// Operations without a good sample, codes without a sample, samples without an operation.
fn missing<E: ContractError>(
    table: &[Operation],
    cases: &[Case],
    elsewhere: &[Code],
) -> Vec<String> {
    let mut findings = Vec::new();
    for operation in table {
        let good = |c: &Case| c.operation == operation.name && c.answer.is_some();
        if !cases.iter().any(good) {
            findings.push(format!("{}: no sample with an answer", operation.full_name));
        }
    }
    let refused: BTreeSet<&str> = cases
        .iter()
        .filter_map(|c| c.refusal.as_ref().map(|r| r.code.as_str()))
        .collect();
    for code in E::codes() {
        match (
            refused.contains(code.to_string().as_str()),
            elsewhere.contains(&code),
        ) {
            (false, false) => findings.push(format!("{code}: no sample with this refusal")),
            (true, true) => findings.push(format!("{code}: has a sample and stands elsewhere")),
            _ => {}
        }
    }
    for case in cases {
        if !table.iter().any(|o| o.name == case.operation) {
            findings.push(format!("{}: no operation {}", case.name, case.operation));
        }
    }
    findings
}

/// The call of one kind of caller, without a key.
fn call_of(access: &Access) -> Option<Call> {
    let principal = match access.caller {
        Caller::System => Principal::module(access.only.first().copied().unwrap_or(MODULE)),
        Caller::Connector => Principal::connector("sample"),
        Caller::Staff => Principal::staff(StaffId::parse(STAFF).ok()?),
        person => Principal::person(person, PartyId::parse(PERSON).ok()?)?,
    };
    let deadline = Instant::from_unix_millis(DEADLINE).ok()?;
    Some(Call::new(principal, deadline))
}

/// The call of a sample, with a key.
fn call_for(operation: &Operation, case: &Case) -> Result<Call, String> {
    let wanted = case.caller.as_deref();
    let access = operation
        .access
        .iter()
        .find(|access| wanted.is_none_or(|word| access.caller.word() == word))
        .ok_or("the declaration does not name this caller")?;
    let key = UuidText::parse(KEY).map_err(|_| "unusable key")?;
    let call = call_of(access).ok_or("no principal for this caller")?;
    Ok(call.with_key(key))
}

fn request_of(case: &Case) -> Value {
    case.request
        .clone()
        .unwrap_or_else(|| Value::Object(crate::Object::new()))
}

async fn sample<B: Bench>(
    bench: &B,
    table: &'static [Operation],
    case: &Case,
) -> Result<(), String> {
    let operation = Operation::find(table, &case.operation).map_err(|_| "no such operation")?;
    let call = call_for(operation, case)?;
    let door = bench.stage(&case.given).await;
    let outcome = door.call(&call, &case.operation, request_of(case)).await;
    match (&case.answer, &case.refusal, outcome) {
        (Some(wanted), _, Ok(given)) => same(wanted, given, &case.varies),
        (Some(_), _, Err(refused)) => Err(format!("refused with {}", refused.failure)),
        (None, Some(wanted), Err(refused)) => {
            let code = refused.failure.code().to_string();
            if code != wanted.code {
                return Err(format!("refused with {code} instead of {}", wanted.code));
            }
            if refused.details == wanted.values {
                Ok(())
            } else {
                Err(format!("the values of {code} differ"))
            }
        }
        (None, _, _) => Err("answered instead of refused".to_owned()),
    }
}

/// Compares an answer with its sample, but for the places that differ from run to run.
fn same(wanted: &Value, mut given: Value, varies: &[String]) -> Result<(), String> {
    let mut wanted = wanted.clone();
    for path in varies {
        let steps: Vec<&str> = path.split('.').collect();
        if !cut(&mut given, &steps) || !cut(&mut wanted, &steps) {
            return Err(format!("{path} is absent"));
        }
    }
    match difference(&wanted, &given) {
        None => Ok(()),
        Some(path) => Err(format!("the answer differs from the sample at {path}")),
    }
}

/// The path of the first difference, without any value.
fn difference(wanted: &Value, given: &Value) -> Option<String> {
    let inside = |step: String, inner: String| match inner.as_str() {
        "" => step,
        _ => format!("{step}.{inner}"),
    };
    match (wanted, given) {
        (Value::Object(wanted), Value::Object(given)) => {
            let steps: BTreeSet<&String> = wanted.keys().chain(given.keys()).collect();
            steps.into_iter().find_map(|step| {
                let (Some(wanted), Some(given)) = (wanted.get(step), given.get(step)) else {
                    return Some(step.clone());
                };
                Some(inside(step.clone(), difference(wanted, given)?))
            })
        }
        (Value::Array(wanted), Value::Array(given)) if wanted.len() == given.len() => {
            let mut places = wanted.iter().zip(given).enumerate();
            places.find_map(|(place, (wanted, given))| {
                Some(inside(place.to_string(), difference(wanted, given)?))
            })
        }
        _ => (wanted != given).then(String::new),
    }
}

/// Removes the value at a path and says whether it was there in every entry.
fn cut(value: &mut Value, steps: &[&str]) -> bool {
    match (value, steps) {
        (Value::Object(object), [last]) => object.remove(*last).is_some(),
        (Value::Object(object), [first, rest @ ..]) => {
            object.get_mut(*first).is_some_and(|inner| cut(inner, rest))
        }
        (Value::Array(items), ["*", rest @ ..]) if !items.is_empty() => {
            let mut all = true;
            for item in items {
                all &= cut(item, rest);
            }
            all
        }
        _ => false,
    }
}

fn code_of(outcome: Result<Value, Refused>) -> String {
    outcome.map_or_else(|r| r.failure.code().to_string(), |_| "an answer".to_owned())
}

/// What holds for every operation, shown with one good sample of it.
async fn general<B: Bench>(
    bench: &B,
    operation: &'static Operation,
    good: &Case,
    own: &[&Case],
) -> Vec<String> {
    let call = match call_for(operation, good) {
        Ok(call) => call,
        Err(fault) => return vec![fault],
    };
    let mut findings = Vec::new();
    let mut expect = |what: &str, code: &str, wanted: &str| {
        if code != wanted {
            findings.push(format!("{what}: {code} instead of {wanted}"));
        }
    };
    let name = operation.name;

    let door = bench.stage(&good.given).await;
    let mut unknown = request_of(good);
    if let Value::Object(fields) = &mut unknown {
        fields.insert("notAField".to_owned(), Value::Bool(true));
    }
    let code = code_of(door.call(&call, name, unknown).await);
    expect("an unknown field", &code, "WLT-0002");

    for caller in Caller::ALL {
        let access = Access {
            caller,
            only: &[],
            needs: &[],
        };
        let named = operation.access.iter().any(|a| a.caller == caller);
        let Some(wrong) = call_of(&access).filter(|_| !named) else {
            continue;
        };
        let wrong = call
            .key()
            .cloned()
            .map_or(wrong.clone(), |key| wrong.with_key(key));
        let code = code_of(door.call(&wrong, name, request_of(good)).await);
        expect(&format!("the caller {}", caller.word()), &code, "WLT-0005");
    }
    if operation
        .access
        .iter()
        .any(|a| a.caller == Caller::System && !a.only.is_empty())
    {
        let stranger = Call::new(Principal::module(STRANGER), call.deadline());
        let stranger = call
            .key()
            .cloned()
            .map_or(stranger.clone(), |key| stranger.with_key(key));
        let code = code_of(door.call(&stranger, name, request_of(good)).await);
        expect("a module that is not named", &code, "WLT-0005");
    }
    if operation.changes() {
        let without = Call::new(call.principal().clone(), call.deadline());
        let code = code_of(door.call(&without, name, request_of(good)).await);
        expect("a change without a key", &code, "WLT-0002");
        findings.extend(repeats(bench, operation, good, own, &call).await);
    }
    findings
}

/// A repeat gets the first answer; the key of another content is refused.
async fn repeats<B: Bench>(
    bench: &B,
    operation: &Operation,
    good: &Case,
    own: &[&Case],
    call: &Call,
) -> Vec<String> {
    let door = bench.stage(&good.given).await;
    let first = door.call(call, operation.name, request_of(good)).await;
    let second = door.call(call, operation.name, request_of(good)).await;
    let mut findings = Vec::new();
    if !matches!((&first, &second), (Ok(a), Ok(b)) if a == b) {
        findings.push("a repeat does not get the first answer".to_owned());
    }
    let content = request_of(good);
    let Some(other) = own.iter().map(|c| request_of(c)).find(|r| *r != content) else {
        findings.push("needs a second sample with another request".to_owned());
        return findings;
    };
    let code = code_of(door.call(call, operation.name, other).await);
    if code != "WLT-0007" {
        findings.push(format!(
            "the key with other content: {code} instead of WLT-0007"
        ));
    }
    findings
}
