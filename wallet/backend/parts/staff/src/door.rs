// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The door over the database, for the operations that only read; every other name stays
//! unknown. And the records of the calls.

use std::sync::Arc;
use std::time::Duration;

use configuration::{ConfigApi as _, Configuration, Storage, op};
use kit_contract::{Body, Call, Declared, Door, Halted, Operation, enter, leave};
use kit_db::{Cause, Context, Database, Deadline, Digest, Principal, Request, Trace};
use kit_errors::Class;
use kit_ids::Random;
use kit_program::server::{Audit, Told};
use kit_record::{Journal, Kind, Op, Peer, Record, Signal};

const TIME: Duration = Duration::from_secs(10);

/// A context for one call, with a trace of its own.
pub(crate) fn context(
    database: &Database,
    random: &dyn Random,
    principal: &str,
) -> Option<Context> {
    let mut trace = [0; 16];
    random.fill(&mut trace);
    let request = Request {
        trace: Trace::new(trace),
        hash: Digest::new([0; 32]),
        principal: Principal::parse(principal).ok()?,
    };
    Some(Context::new(database, Deadline::after(TIME), request))
}

const SERVED: &[Operation] = &[
    *<op::GetVersion as Declared>::OPERATION,
    *<op::ListVersions as Declared>::OPERATION,
];

pub(crate) struct Reading {
    pub(crate) module: Configuration,
    pub(crate) database: Database,
    pub(crate) random: Arc<dyn Random>,
}

impl Door for Reading {
    fn operations(&self) -> &'static [Operation] {
        SERVED
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        let mut ctx = context(&self.database, self.random.as_ref(), "configuration")
            .ok_or_else(kit_contract::unknown_operation)?;
        if operation == <op::GetVersion as Declared>::OPERATION.name {
            let (admitted, request) = enter::<op::GetVersion>(call, request)?;
            let answer = self.module.get_version(&mut ctx, &admitted, request).await;
            return Ok(leave(&answer?));
        }
        if operation == <op::ListVersions as Declared>::OPERATION.name {
            let (admitted, request) = enter::<op::ListVersions>(call, request)?;
            let answer = self
                .module
                .list_versions(&mut ctx, &admitted, request)
                .await;
            return Ok(leave(&answer?));
        }
        Err(kit_contract::unknown_operation())
    }
}

pub(crate) struct Records {
    pub(crate) journal: Journal,
    pub(crate) database: Database,
    pub(crate) random: Arc<dyn Random>,
}

fn record(told: Told) -> Record {
    let Some(operation) = told.operation else {
        return Record::signal(Signal::PartRefused);
    };
    let kind = match told.refused {
        None => Kind::Call,
        Some(_) => Kind::Denied,
    };
    let record = Record::new(kind, Op::Operation(operation));
    match told.module {
        Some(module) => record.peer(Peer::Module(module)),
        None => record,
    }
}

impl Audit for Records {
    async fn record(&self, told: Told) -> bool {
        let Some(mut ctx) = context(&self.database, self.random.as_ref(), "configuration") else {
            return false;
        };
        let cause = Cause::operation("config.Record");
        let mut records = vec![record(told)];
        // A claim of a part that the certificate does not bear is a signal (security §5).
        if told.refused == Some(Class::PermissionDenied) {
            records.push(Record::signal(Signal::PartRefused));
        }
        let written = self.journal.write_alone(&mut ctx, Storage, cause, &records);
        written.await.is_ok()
    }
}
