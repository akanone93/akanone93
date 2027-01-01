// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the door of one module stands on in this program: its database and its records
//! (`PRF-012`). A module without a record limit in its database cannot write a record, so
//! nothing of it is answered or changed.

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use kit_contract::{Approved, Call, Code, Effect, EntityRef, Host, Module, Operation, Undone};
use kit_db::{
    Cause, Context, Database, Deadline, Digest, IdempotencyKey, Owner, Principal, Request, Trace,
    Tx,
};
use kit_errors::Class;
use kit_errors::GeneralError;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{ApprovalId, Clock as _, Instant, PartyId, SystemClock};
use kit_record::{Journal, Kind, Op, Peer, Record, Signal};
use kit_request::{
    PassFault, Passed, Received, Refused, Setup, UseFault, check_with_copies, record_refusal,
    use_pass, use_purpose,
};
use proofs::Keys;

use crate::staffed::{Asks, Signers};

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
    /// What is needed to check the passes of persons; without it every one is refused.
    pub persons: Option<Persons>,
    /// The stop orders of the watch; none only where no program serves.
    pub orders: Option<Held>,
}

/// The stop orders of this program and who it is.
pub struct Held {
    /// What the watch has ordered.
    pub orders: Arc<crate::orders::Orders>,
    /// Who this program is.
    pub home: kit_request::Home,
    /// The rights of staff that this program has checked itself (STF-020).
    pub staff: Arc<crate::staffed::StaffRights>,
}

/// What a program knows to check passes.
pub struct Persons {
    /// Cell, program and the signers of tokens.
    pub setup: Setup,
    /// The keys that sign tokens, as they came with the installation.
    pub keys: Keys,
    /// Who tells the rights of a person who acts for somebody else; without it every such call
    /// is refused.
    pub rights: Option<Arc<dyn RightsSource>>,
    /// How approvals are checked; without it no approval counts.
    pub approvals: Option<Arc<crate::approved::Approvals>>,
}

/// The rights of a person for a party, as `party.CheckRight` tells them.
pub trait RightsSource: Send + Sync + 'static {
    /// Which of the rights that `operation` asks of such a person the person holds; nothing if
    /// nobody can tell or the person may not act for this party.
    fn rights<'a>(
        &'a self,
        person: PartyId,
        whom: &'a EntityRef,
        operation: &'static Operation,
    ) -> Pin<Box<dyn Future<Output = Option<Vec<Code>>> + Send + 'a>>;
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

    /// Checks the pass of a request. Without an answer of its own every pass is refused.
    fn pass(
        &self,
        _: &Asked,
        _: &Received<'_>,
        _: Instant,
    ) -> impl Future<Output = Result<Passed, PassFault>> + Send {
        std::future::ready(Err(PassFault::Session))
    }

    /// What a stop order refuses this operation of this person with, if it does.
    fn held(&self, _: &'static Operation, _: Option<&str>) -> Option<Class> {
        None
    }

    /// The rights of a person who acts for somebody else; nothing refuses the call.
    fn rights(
        &self,
        _: &Passed,
        _: &'static Operation,
    ) -> impl Future<Output = Option<Vec<Code>>> + Send {
        std::future::ready(None)
    }

    /// The permissions of a person of the staff, from the lists that this program has checked.
    fn staff_rights(&self, _: &Passed, _: &'static Operation) -> Vec<Code> {
        Vec::new()
    }

    /// Who of the staff has signed this request, by the lists that this program has checked.
    fn signers(&self, _: &Asks<'_>) -> Signers {
        Signers::Nobody
    }

    /// The evidence of the approval that a request shows, for an operation with a mark: only
    /// what `identity` confirms for the content made here.
    fn approval(
        &self,
        _: &Passed,
        _: &'static Operation,
        _: &Showing<'_>,
    ) -> impl Future<Output = Option<Approved>> + Send {
        std::future::ready(None)
    }

    /// Records a read without a person with its purpose and how many records it gave; false
    /// if that could not be written, and then nothing of it is answered (`ARC-088`).
    fn read(
        &self,
        _: &Asked,
        _: &kit_contract::Principal,
        _: &'static Operation,
        _: u64,
    ) -> impl Future<Output = bool> + Send {
        std::future::ready(false)
    }

    /// Writes the records of a refused pass; false if they could not be written.
    fn refused(
        &self,
        _: &Asked,
        _: &'static Operation,
        _: Refused<'_>,
    ) -> impl Future<Output = bool> + Send {
        std::future::ready(false)
    }
}

/// What a request shows for an approval.
pub struct Showing<'a> {
    /// The request as it came.
    pub content: &'a [u8],
    /// Its idempotency key.
    pub key: Option<&'a str>,
    /// The approval that it names in `wallet-approval`.
    pub named: Option<ApprovalId>,
}

/// The request as every cause and repeat knows it.
#[derive(Clone)]
pub struct Asked {
    pub(crate) principal: String,
    pub(crate) hash: [u8; 32],
    pub(crate) trace: [u8; 16],
    pub(crate) deadline: Deadline,
    pub(crate) passed: Option<Arc<Passed>>,
    /// Set when the pass had led to a change before.
    pub(crate) used: Arc<AtomicBool>,
}

impl Asked {
    pub(crate) fn was_used(&self) -> bool {
        self.used.load(Ordering::SeqCst)
    }
}

/// The ground of one call, which the door of the module gets.
pub struct PerCall<M> {
    /// The ground of the program.
    pub ground: Arc<Ground<M>>,
    /// The request.
    pub asked: Asked,
}

impl<M> Clone for PerCall<M> {
    fn clone(&self) -> Self {
        Self {
            ground: self.ground.clone(),
            asked: self.asked.clone(),
        }
    }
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

    async fn pass(
        &self,
        asked: &Asked,
        received: &Received<'_>,
        now: Instant,
    ) -> Result<Passed, PassFault> {
        let persons = self.persons.as_ref().ok_or(PassFault::Token)?;
        let mut context = self.context(asked).ok_or(PassFault::Session)?;
        let (setup, keys) = (&persons.setup, &persons.keys);
        check_with_copies(setup, keys, &mut context, self.module, received, now).await
    }

    fn held(&self, operation: &'static Operation, party: Option<&str>) -> Option<Class> {
        let held = self.orders.as_ref()?;
        held.orders.refusal(held.home, operation, party)
    }

    fn staff_rights(&self, passed: &Passed, operation: &'static Operation) -> Vec<Code> {
        let (Some(held), Some(who)) = (self.orders.as_ref(), passed.staff_person()) else {
            return Vec::new();
        };
        let now = u64::try_from(SystemClock.now().unix_millis()).unwrap_or(u64::MAX);
        let reads = operation.effect == Effect::Reads;
        held.staff.permissions(&who.to_string(), reads, now)
    }

    fn signers(&self, asks: &Asks<'_>) -> Signers {
        let held = self.orders.as_ref();
        held.map_or(Signers::Nobody, |held| held.staff.signers(asks))
    }

    async fn approval(
        &self,
        passed: &Passed,
        operation: &'static Operation,
        showing: &Showing<'_>,
    ) -> Option<Approved> {
        let approvals = self.persons.as_ref()?.approvals.as_ref()?;
        approvals.evidence(passed, operation, showing).await
    }

    async fn rights(&self, passed: &Passed, operation: &'static Operation) -> Option<Vec<Code>> {
        let source = self.persons.as_ref()?.rights.as_ref()?;
        let (person, whom) = (passed.party()?, passed.acting_for()?);
        source.rights(person, whom, operation).await
    }

    async fn read(
        &self,
        asked: &Asked,
        principal: &kit_contract::Principal,
        operation: &'static Operation,
        records: u64,
    ) -> bool {
        let Some(mut context) = self.context(asked) else {
            return false;
        };
        self.boundaries
            .step_boundary(Boundary::new("program.Call", "read", Moment::BeforeChange));
        let (module, journal) = (self.module, &self.journal);
        let written = context.transaction_boxed(Cause::operation("kit.Record"), |tx| {
            Box::pin(use_purpose(
                tx, module, journal, principal, operation, records,
            ))
        });
        written.await.is_ok()
    }

    async fn refused(
        &self,
        asked: &Asked,
        operation: &'static Operation,
        refused: Refused<'_>,
    ) -> bool {
        let Some(mut context) = self.context(asked) else {
            return false;
        };
        self.boundaries.step_boundary(Boundary::new(
            "program.Call",
            "refusal",
            Moment::BeforeChange,
        ));
        let (module, journal) = (self.module, &self.journal);
        let written = record_refusal(&mut context, module, journal, operation, refused);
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
        let ground = &self.ground;
        if let Some(passed) = &self.asked.passed {
            let field = "idempotency_key";
            let invalid = || Undone::Halted(GeneralError::InvalidRequest { field }.into());
            let key = call.key().ok_or_else(invalid)?;
            let key = IdempotencyKey::parse(key.as_str()).map_err(|_| invalid())?;
            let (module, journal) = (ground.module, &ground.journal);
            let used = use_pass(tx, module, journal, passed, operation, key).await;
            return used.map_err(|fault| match fault {
                UseFault::Used => {
                    self.asked.used.store(true, Ordering::SeqCst);
                    Undone::Halted(GeneralError::NotAuthenticated.into())
                }
                UseFault::Database(error) => error.into(),
            });
        }
        let kind = match operation.effect {
            Effect::Reads => Kind::Call,
            Effect::Writes | Effect::Acts => Kind::Change,
        };
        let record = Record::new(kind, Op::Operation(operation));
        let record = from(record, call.principal().calling_module());
        ground.journal.write(tx, ground.module, &record).await?;
        Ok(())
    }
}
