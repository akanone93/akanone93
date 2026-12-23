// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The script from which a fake answers.

use core::fmt;
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use kit_errors::{Failure, GeneralError};
use serde_json::Value;

use crate::refusal::{general, is_fault};
use crate::samples::{Case, RefusalCase, read};
use crate::{Call, ContractError, Operation, Refusal, Wire, registered};

/// Why a script cannot be used: its text, or a request that it does not foresee.
#[derive(Debug)]
pub struct ScriptFault(String);

impl fmt::Display for ScriptFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "script of the fake: {}", self.0)
    }
}

impl core::error::Error for ScriptFault {}

/// Principal, operation and key: the scope in which a first answer is kept.
type Scope = (&'static str, String, &'static str, String);

#[derive(Default)]
struct Memory {
    /// Request and first answer of every key.
    first: BTreeMap<Scope, (Value, Reply)>,
    /// How often a request was carried out.
    turns: BTreeMap<String, usize>,
    carried_out: Vec<String>,
}

#[derive(Clone)]
enum Reply {
    Answer(Value),
    Refusal(RefusalCase),
}

/// Answers requests from a list of cases. A request that several cases name gets their answers
/// one after the other and then always the last. A request that no case names is a fault of the
/// test and gives `WLT-0001`.
pub struct Script {
    table: &'static [Operation],
    cases: Vec<Case>,
    memory: Mutex<Memory>,
}

impl Script {
    /// Reads a script for the operations of a table.
    ///
    /// # Errors
    /// The case that cannot be read, or that names an unknown operation or code.
    pub fn read(text: &str, table: &'static [Operation]) -> Result<Self, ScriptFault> {
        let cases = read(text).map_err(ScriptFault)?;
        for case in &cases {
            if Operation::find(table, &case.operation).is_err() {
                let fault = format!("{}: no operation {}", case.name, case.operation);
                return Err(ScriptFault(fault));
            }
            if let Some(refusal) = &case.refusal
                && registered(&refusal.code).is_none()
            {
                let fault = format!("{}: no code {}", case.name, refusal.code);
                return Err(ScriptFault(fault));
            }
        }
        Ok(Self {
            table,
            cases,
            memory: Mutex::default(),
        })
    }

    /// The same script with the cases of one situation only.
    #[must_use]
    pub fn only(mut self, given: &str) -> Self {
        self.cases.retain(|case| case.given == given);
        self
    }

    /// The names of the operations that were carried out, in their order.
    #[must_use]
    pub fn carried_out(&self) -> Vec<String> {
        let memory = self.memory.lock().unwrap_or_else(PoisonError::into_inner);
        memory.carried_out.clone()
    }

    /// Answers one request as the script says. A change is kept by its key: a repeat gets the
    /// first answer, other content is refused with `WLT-0007`. A general refusal is not kept,
    /// so that a lost answer can be followed by the result.
    ///
    /// # Errors
    /// The refusal of the script, or of the declaration of the operation.
    pub fn answer<Q: Wire, A: Wire, E: ContractError>(
        &self,
        call: &Call,
        name: &str,
        request: &Q,
    ) -> Result<A, Refusal<E>> {
        let operation = Operation::find(self.table, name)?;
        operation.admit(call)?;
        let content = request.write();
        let mut memory = self.memory.lock().unwrap_or_else(PoisonError::into_inner);
        let scope = call.key().map(|key| {
            let principal = call.principal();
            let caller = principal.caller().word();
            let name = principal.name().to_owned();
            (caller, name, operation.name, key.to_string())
        });
        let kept = scope.as_ref().and_then(|scope| memory.first.get(scope));
        if let Some((first, reply)) = kept {
            if *first != content {
                return Err(GeneralError::KeyReused.into());
            }
            return deliver(reply.clone());
        }
        let reply = self.next::<Q>(&mut memory, operation.name, &content);
        let reply = reply?;
        if let Some(scope) = scope
            && operation.changes()
            && lasts(&reply)
        {
            memory.first.insert(scope, (content, reply.clone()));
        }
        drop(memory);
        deliver(reply)
    }

    fn next<Q: Wire>(
        &self,
        memory: &mut Memory,
        name: &str,
        content: &Value,
    ) -> Result<Reply, Failure> {
        let fits = |case: &&Case| {
            let same = |wanted: &Value| {
                Q::read(wanted.clone()).is_ok_and(|request| request.write() == *content)
            };
            case.operation == name && case.request.as_ref().is_none_or(same)
        };
        let fitting: Vec<&Case> = self.cases.iter().filter(fits).collect();
        let turn = memory.turns.entry(format!("{name} {content}")).or_default();
        let case = fitting.get(*turn).or(fitting.last()).ok_or_else(|| {
            let fault = format!("no case for this request of {name}");
            Failure::internal(ScriptFault(fault))
        })?;
        *turn = turn.saturating_add(1);
        memory.carried_out.push(name.to_owned());
        match (&case.answer, &case.refusal) {
            (Some(answer), _) => Ok(Reply::Answer(answer.clone())),
            (None, Some(refusal)) => Ok(Reply::Refusal(refusal.clone())),
            (None, None) => Err(Failure::internal(ScriptFault(case.name.clone()))),
        }
    }
}

/// Whether a reply ends the intention: an answer, or a refusal by a module.
fn lasts(reply: &Reply) -> bool {
    match reply {
        Reply::Answer(_) => true,
        Reply::Refusal(refusal) => !refusal.code.starts_with("WLT-00"),
    }
}

fn deliver<A: Wire, E: ContractError>(reply: Reply) -> Result<A, Refusal<E>> {
    let unusable = |fault: String| Failure::internal(ScriptFault(fault));
    let unreadable = |misfit| unusable(format!("a reply does not fit its type: {misfit:?}"));
    match reply {
        Reply::Answer(answer) => Ok(A::read(answer).map_err(unreadable)?),
        Reply::Refusal(RefusalCase { code, values }) => {
            let known = registered(&code).filter(|code| !is_fault(*code));
            let known = known.ok_or_else(|| unusable(format!("{code} is no refusal")))?;
            if let Some(error) = general(known) {
                return Err(error.into());
            }
            if let Some(error) = E::build(known, values.clone()).map_err(unreadable)? {
                return Err(error.into());
            }
            let below = E::below(known, values).map_err(unreadable)?;
            Err(match below {
                Some(refused) => refused.into(),
                None => unusable(format!("{code} is of no module below")).into(),
            })
        }
    }
}
