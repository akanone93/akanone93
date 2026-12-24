// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The script from which a fake answers.

use core::fmt;
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use kit_errors::{Failure, GeneralError, Unresolved};
use serde_json::Value;

use crate::refusal::{general, is_fault, unknown_code};
use crate::samples::{Case, RefusalCase, UnknownCase, read};
use crate::wire::member;
use crate::{
    Admitted, CommitWith, Commits, ContractError, Declared, Effect, Halt, Operation, Refusal,
    Scope, Wire, registered,
};

/// Why a script cannot be used: its text, or a request that it does not foresee.
#[derive(Debug)]
pub struct ScriptFault(String);

impl fmt::Display for ScriptFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "script of the fake: {}", self.0)
    }
}

impl core::error::Error for ScriptFault {}

fn unusable(fault: String) -> Failure {
    Failure::internal(ScriptFault(fault))
}

/// A place in which a first answer is kept; each part of a file has its own.
type Place = (Scope, Option<u64>);

#[derive(Default)]
struct Memory {
    /// Request and first answer of every key.
    first: BTreeMap<Place, (Value, Reply)>,
    /// How often a request was carried out.
    turns: BTreeMap<String, usize>,
    carried_out: Vec<String>,
    effects: usize,
}

#[derive(Clone)]
enum Reply {
    Answer(Value),
    Refusal(RefusalCase),
    Unknown(UnknownCase),
}

impl Reply {
    fn of(case: &Case) -> Option<Self> {
        let answer = case.answer.clone().map(Self::Answer);
        let refusal = || case.refusal.clone().map(Self::Refusal);
        let unknown = || case.unknown.clone().map(Self::Unknown);
        answer.or_else(refusal).or_else(unknown)
    }

    /// Whether it ends the intention: an answer, or a refusal by a module.
    fn lasts(&self) -> bool {
        match self {
            Self::Answer(_) => true,
            Self::Refusal(refusal) => !refusal.code.starts_with("WLT-00"),
            Self::Unknown(_) => false,
        }
    }
}

/// Answers requests from a list of cases. A request that several cases name gets their answers
/// one after the other and then always the last. A request that no case names is a fault of the
/// test and gives `WLT-0001`.
///
/// A case that names the caller or the approval of a request is preferred to one that does not.
pub struct Script {
    cases: Vec<Case>,
    memory: Mutex<Memory>,
}

impl Script {
    /// Reads a script for the operations of a table.
    ///
    /// # Errors
    /// The case that cannot be read, that names an unknown operation or code, or that lets an
    /// operation end unknown that does not act.
    pub fn read(text: &str, table: &'static [Operation]) -> Result<Self, ScriptFault> {
        let cases = read(text).map_err(ScriptFault)?;
        for case in &cases {
            let fault = |what: String| Err(ScriptFault(format!("{}: {what}", case.name)));
            let Ok(operation) = Operation::find(table, &case.operation) else {
                return fault(format!("no operation {}", case.operation));
            };
            if let Some(refusal) = &case.refusal
                && registered(&refusal.code).is_none()
            {
                return fault(format!("no code {}", refusal.code));
            }
            if let Some(unknown) = &case.unknown {
                if operation.effect != Effect::Acts {
                    return fault("only an operation that acts can end unknown".to_owned());
                }
                if unknown_code(&unknown.code).is_none() {
                    return fault(format!(
                        "{} is not the code of an unknown result",
                        unknown.code
                    ));
                }
                if unknown.to_read().is_none() {
                    return fault("it names one movement or one record".to_owned());
                }
            }
        }
        Ok(Self {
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

    /// How many changes were carried out: requests of an operation that changes something,
    /// except repeats and refusals.
    #[must_use]
    pub fn effects(&self) -> usize {
        let memory = self.memory.lock().unwrap_or_else(PoisonError::into_inner);
        memory.effects
    }

    /// Answers one request of an operation that reads or writes.
    ///
    /// # Errors
    /// The refusal of the script.
    pub fn answer<O: Declared, E: ContractError>(
        &self,
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<O::Answer, Refusal<E>> {
        match self.reply(admitted, request)?.0 {
            Reply::Answer(answer) => Ok(answered::<O>(answer)?),
            Reply::Refusal(refusal) => Err(refused(refusal)?),
            Reply::Unknown(_) => Err(unusable("only an operation that acts".to_owned()).into()),
        }
    }

    /// Answers one request of an operation that acts.
    ///
    /// # Errors
    /// The refusal or the unknown result of the script.
    pub fn act<O: Declared, E: ContractError>(
        &self,
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<O::Answer, Halt<E>> {
        ended::<O, E>(self.reply(admitted, request)?.0)
    }

    /// Answers one request of an operation that acts, and runs the changes of its caller with
    /// the first answer. If they fail, nothing was carried out.
    ///
    /// # Errors
    /// The refusal or the unknown result of the script, or the failure of the changes.
    pub async fn commit<S, O, E, W>(
        &self,
        ctx: &mut S::Context,
        admitted: &Admitted<O>,
        request: &O::Request,
        with: &W,
    ) -> Result<O::Answer, Halt<E>>
    where
        S: Commits,
        O: Declared,
        E: ContractError,
        W: CommitWith<S, O::Answer>,
    {
        let (reply, is_first) = self.reply(admitted, request)?;
        let answer = ended::<O, E>(reply)?;
        if is_first && let Err(failure) = S::commit(ctx, &answer, with).await {
            self.take_back(admitted, request);
            return Err(failure.into());
        }
        Ok(answer)
    }

    /// Forgets the change that was carried out for this key.
    fn take_back<O: Declared>(&self, admitted: &Admitted<O>, request: &O::Request) {
        let mut memory = self.memory.lock().unwrap_or_else(PoisonError::into_inner);
        let place = place(admitted, &request.write());
        if place.is_some_and(|place| memory.first.remove(&place).is_some()) {
            memory.effects = memory.effects.saturating_sub(1);
            let name = O::OPERATION.name;
            let last = memory.carried_out.iter().rposition(|done| done == name);
            last.map(|last| memory.carried_out.remove(last));
        }
    }

    /// The reply of the script, and whether it is the first one for its key. A change is kept by
    /// its key: a repeat gets the first reply, other content is refused with `WLT-0007`. A
    /// general refusal and an unknown result are not kept, so that a lost answer can be followed
    /// by the result.
    fn reply<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<(Reply, bool), Failure> {
        let operation = O::OPERATION;
        let content = request.write();
        let mut memory = self.memory.lock().unwrap_or_else(PoisonError::into_inner);
        let place = place(admitted, &content);
        if let Some((first, reply)) = place.as_ref().and_then(|p| memory.first.get(p)) {
            if *first != content {
                return Err(GeneralError::KeyReused.into());
            }
            return Ok((reply.clone(), false));
        }
        let reply = self.next(&mut memory, admitted, &content)?;
        memory.carried_out.push(operation.name.to_owned());
        if operation.changes() && !matches!(reply, Reply::Refusal(_)) {
            memory.effects = memory.effects.saturating_add(1);
        }
        if let Some(place) = place.filter(|_| reply.lasts()) {
            memory.first.insert(place, (content, reply.clone()));
        }
        Ok((reply, true))
    }

    fn next<O: Declared>(
        &self,
        memory: &mut Memory,
        admitted: &Admitted<O>,
        content: &Value,
    ) -> Result<Reply, Failure> {
        let name = O::OPERATION.name;
        let caller = admitted.principal().caller().word();
        let shown = admitted.evidence().words();
        let same = |wanted: &Value| {
            O::Request::read(wanted.clone()).is_ok_and(|request| request.write() == *content)
        };
        let fits = |case: &&Case| {
            case.operation == name
                && case.request.as_ref().is_none_or(same)
                && case.approval().is_none_or(|words| words == shown)
        };
        let fitting: Vec<&Case> = self.cases.iter().filter(fits).collect();
        let own = |case: &Case| case.caller.as_deref().is_none_or(|word| word == caller);
        let exact = |case: &Case| {
            usize::from(case.caller.is_some()).saturating_add(usize::from(case.approval.is_some()))
        };
        let best = fitting.iter().filter(|c| own(c)).map(|c| exact(c)).max();
        let chosen: Vec<&Case> = match best {
            Some(best) => {
                let is_best = |c: &&Case| own(c) && exact(c) == best;
                fitting.into_iter().filter(is_best).collect()
            }
            None => fitting.into_iter().filter(|c| !c.foreign).collect(),
        };
        let turn = memory
            .turns
            .entry(format!("{name} {caller} {shown:?} {content}"));
        let turn = turn.or_default();
        let case = chosen.get(*turn).or(chosen.last());
        *turn = turn.saturating_add(1);
        let reply = case.and_then(|case| Reply::of(case));
        reply.ok_or_else(|| unusable(format!("no case for this request of {name} by {caller}")))
    }
}

/// Where the first reply to a change is kept; nothing for an operation that only reads.
fn place<O: Declared>(admitted: &Admitted<O>, content: &Value) -> Option<Place> {
    let operation = O::OPERATION;
    let position = member(content, operation.part)
        .map(|part| part.get("position").and_then(Value::as_u64).unwrap_or(0));
    let scope = admitted.scope().filter(|_| operation.changes());
    scope.map(|scope| (scope, position))
}

/// The end of an operation that acts.
fn ended<O: Declared, E: ContractError>(reply: Reply) -> Result<O::Answer, Halt<E>> {
    match reply {
        Reply::Answer(answer) => Ok(answered::<O>(answer)?),
        Reply::Refusal(refusal) => Err(refused::<E>(refusal)?.into()),
        Reply::Unknown(case) => {
            let known = unknown_code(&case.code).zip(case.to_read());
            let (code, to_read) = known.ok_or_else(|| unusable(format!("no {}", case.code)))?;
            Err(Unresolved::new(code, to_read).into())
        }
    }
}

fn unreadable(misfit: crate::Misfit) -> Failure {
    unusable(format!("a reply does not fit its type: {misfit:?}"))
}

fn answered<O: Declared>(answer: Value) -> Result<O::Answer, Failure> {
    O::Answer::read(answer).map_err(unreadable)
}

/// The refusal of a case, or the fault that makes the case unusable.
fn refused<E: ContractError>(case: RefusalCase) -> Result<Refusal<E>, Failure> {
    let RefusalCase { code, values } = case;
    let known = registered(&code).filter(|code| !is_fault(*code));
    let known = known.ok_or_else(|| unusable(format!("{code} is no refusal")))?;
    if let Some(error) = general(known) {
        return Ok(error.into());
    }
    if let Some(error) = E::build(known, values.clone()).map_err(unreadable)? {
        return Ok(error.into());
    }
    let below = E::below(known, values).map_err(unreadable)?;
    let below = below.ok_or_else(|| unusable(format!("{code} is of no module below")))?;
    Ok(below.into())
}
