// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The records of a used and of a refused pass and purpose: one line for a module.

use kit_contract::{EntityRef, Module, Operation, Principal};
use kit_db::{Cause, Context, DbError, IdempotencyKey, Owner, Tx};
use kit_errors::{Code, Failure, GeneralError};
use kit_record::{Journal, Kind, Op, Peer, Purpose, Record, Signal};

use crate::pass::PassFault;
use crate::passed::Passed;
use crate::purpose::PurposeRefusal;
use crate::register::{UseFault, record};

/// What was refused before a module did anything.
#[derive(Clone, Copy, Debug)]
pub enum Refused<'a> {
    /// The pass did not pass a check.
    Pass(PassFault),
    /// The pass has led to a change before.
    Used(&'a Passed),
    /// A call without a person.
    Purpose(&'a Principal, PurposeRefusal),
}

fn code(error: GeneralError) -> Code {
    Failure::from(error).code()
}

fn of_pass(passed: &Passed, record: Record) -> Record {
    // A pass without a token names nobody.
    let Some(session) = passed.session() else {
        return record;
    };
    let session = session.to_string();
    let person = passed
        .party()
        .map_or_else(|| session.clone(), |party| party.to_string());
    // Both are entity IDs; a text that were none would be left out.
    let record = match EntityRef::parse(&person) {
        Ok(id) => record.principal(id),
        Err(_) => record,
    };
    match EntityRef::parse(&session) {
        Ok(id) => record.subject(id),
        Err(_) => record,
    }
}

impl Refused<'_> {
    /// The record of the refusal and, where security §5 names one, the signal.
    fn records(self, operation: &'static Operation) -> Vec<Record> {
        let op = Op::Operation(operation);
        let denied = |error| Record::new(Kind::Denied, op).result(code(error));
        let signal = |signal, error| Record::signal(signal).result(code(error));
        match self {
            Self::Pass(fault) => {
                let error = GeneralError::from(fault);
                vec![denied(error), signal(Signal::CallRefused, error)]
            }
            Self::Used(passed) => {
                let error = GeneralError::NotAuthenticated;
                let both = [denied(error), signal(Signal::CallReplayed, error)];
                both.map(|one| of_pass(passed, one)).into()
            }
            Self::Purpose(principal, refusal) => {
                let error = GeneralError::from(refusal);
                let peer = principal
                    .calling_module()
                    .map_or(Peer::Nobody, Peer::Module);
                let mut all = vec![denied(error).peer(peer)];
                // Above the rate of a purpose is not a call without right.
                if !matches!(refusal, PurposeRefusal::Rate(_)) {
                    all.push(signal(Signal::PartRefused, error).peer(peer));
                }
                all
            }
        }
    }
}

/// Writes the records of a refusal, in a transaction of its own.
///
/// # Errors
/// What the database says. The call stays refused.
pub async fn record_refusal<M: Owner>(
    context: &mut Context,
    module: M,
    journal: &Journal,
    operation: &'static Operation,
    refused: Refused<'_>,
) -> Result<(), DbError> {
    let records = refused.records(operation);
    let cause = Cause::operation(operation.stored_name());
    journal.write_alone(context, module, cause, &records).await
}

/// [`record`](crate::record) and, in the same transaction, the record of the call. Make it the
/// last statement of the transaction. After [`UseFault::Used`] the transaction is dropped and
/// [`record_refusal`] tells of it.
///
/// # Errors
/// As [`record`](crate::record).
pub async fn use_pass<M: Owner>(
    tx: &mut Tx<'_>,
    module: M,
    journal: &Journal,
    passed: &Passed,
    operation: &'static Operation,
    key: IdempotencyKey,
) -> Result<(), UseFault> {
    record(tx, module, passed, operation, key).await?;
    let kind = if operation.changes() {
        Kind::Change
    } else {
        Kind::Call
    };
    let told = of_pass(passed, Record::new(kind, Op::Operation(operation)));
    journal.write(tx, module, &told).await?;
    Ok(())
}

/// The record of a read without a person: who, for what purpose, and how many records.
///
/// # Errors
/// What the database says; `NotAllowed` also for a principal without a registered purpose.
pub async fn use_purpose<M: Owner>(
    tx: &mut Tx<'_>,
    module: M,
    journal: &Journal,
    principal: &Principal,
    operation: &'static Operation,
    records: u64,
) -> Result<(), DbError> {
    let caller: Option<Module> = principal.calling_module();
    let asked = caller.zip(principal.purpose());
    let known = asked.and_then(|(from, name)| Some((from, Purpose::of(from, name)?)));
    let (from, purpose) = known.ok_or(DbError::NotAllowed)?;
    let told = Record::new(Kind::Read, Op::Operation(operation))
        .peer(Peer::Module(from))
        .purpose(purpose)
        .size(records);
    journal.write(tx, module, &told).await?;
    Ok(())
}
