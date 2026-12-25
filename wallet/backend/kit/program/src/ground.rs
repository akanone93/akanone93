// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the door of one module stands on in this program: its database and its records
//! (`PRF-012`). A module without a record limit in its database cannot write a record, so
//! nothing of it is answered or changed.

use std::sync::Arc;

use kit_contract::{Call, Effect, Host, Module, Operation, Undone};
use kit_db::{Cause, Context, Database, Deadline, Digest, Owner, Principal, Request, Trace, Tx};
use kit_errors::Class;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_record::{Journal, Kind, Op, Peer, Record, Signal};

/// The database side of one module.
pub struct Ground<M> {
    /// The storage of the module.
    pub module: M,
    /// The connections of the sign-in of this program.
    pub database: Database,
    /// The pen of this instance.
    pub journal: Journal,
    /// The step boundaries.
    pub boundaries: Boundaries,
}

/// One call as the records tell it.
#[derive(Clone, Copy, Debug)]
pub struct Told {
    /// The operation; nothing for a refused connection.
    pub operation: Option<&'static Operation>,
    /// The module that called, once it is checked.
    pub module: Option<Module>,
    /// Why it was refused; nothing for an answer.
    pub refused: Option<Class>,
}

/// Where the records of calls and refusals go (`PRF-012`).
pub trait Audit: Send + Sync + 'static {
    /// Writes the record; false if it could not be written.
    fn record(&self, asked: &Asked, told: Told) -> impl Future<Output = bool> + Send;
}

/// The request as every cause and repeat knows it.
#[derive(Clone)]
pub struct Asked {
    pub(crate) principal: String,
    pub(crate) hash: [u8; 32],
    pub(crate) trace: [u8; 16],
    pub(crate) deadline: Deadline,
}

/// The ground of one call, which the door of the module gets.
pub struct PerCall<M> {
    /// The ground of the program.
    pub ground: Arc<Ground<M>>,
    /// The request.
    pub asked: Asked,
}

fn record(told: Told) -> Record {
    let Some(operation) = told.operation else {
        return Record::signal(Signal::PartRefused);
    };
    let kind = match told.refused {
        None => Kind::Call,
        Some(_) => Kind::Denied,
    };
    from(Record::new(kind, Op::Operation(operation)), told.module)
}

fn from(record: Record, module: Option<Module>) -> Record {
    match module {
        Some(module) => record.peer(Peer::Module(module)),
        None => record,
    }
}

impl<M: Owner> Ground<M> {
    /// A context for work of this program on the schema of the module.
    pub(crate) fn context(&self, asked: &Asked) -> Option<Context> {
        let request = Request {
            trace: Trace::new(asked.trace),
            hash: Digest::new(asked.hash),
            principal: Principal::parse(&asked.principal).ok()?,
        };
        Some(Context::new(&self.database, asked.deadline, request))
    }
}

impl<M: Owner> Audit for Arc<Ground<M>> {
    /// Writes the record of a call alone, in a transaction of its own.
    async fn record(&self, asked: &Asked, told: Told) -> bool {
        let Some(mut context) = self.context(asked) else {
            return false;
        };
        let mut records = vec![record(told)];
        // A claim of a part that the certificate does not bear is a signal (security §5).
        if told.refused == Some(Class::PermissionDenied) {
            records.push(Record::signal(Signal::PartRefused));
        }
        let cause = Cause::operation("kit.Record");
        self.boundaries.step_boundary(Boundary::new(
            "program.Call",
            "record",
            Moment::BeforeChange,
        ));
        let written = self
            .journal
            .write_alone(&mut context, self.module, cause, &records);
        written.await.is_ok()
    }
}

impl<M: Owner> Host for PerCall<M> {
    fn context(&self) -> Option<Context> {
        self.ground.context(&self.asked)
    }

    fn boundaries(&self) -> &Boundaries {
        &self.ground.boundaries
    }

    async fn record<'a>(
        &'a self,
        tx: &'a mut Tx<'_>,
        call: &'a Call,
        operation: &'static Operation,
    ) -> Result<(), Undone> {
        let kind = match operation.effect {
            Effect::Reads => Kind::Call,
            Effect::Writes | Effect::Acts => Kind::Change,
        };
        let record = Record::new(kind, Op::Operation(operation));
        let record = from(record, call.principal().calling_module());
        let ground = &self.ground;
        ground.journal.write(tx, ground.module, &record).await?;
        Ok(())
    }
}
