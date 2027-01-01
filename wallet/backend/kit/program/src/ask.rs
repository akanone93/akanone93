// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One typed call to an operation of another module (`ARC-004`), made from the declaration of
//! the operation, within the limits of the called module (`QLT-023`). Whatever is not a
//! complete answer of this operation is an error and never a yes.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Declared, Effect, Module, Operation, UuidText, Value, Wire};
use kit_errors::{Class, Failure, Handed, Received, Unresolved};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::PartyId;
use kit_request::{Home, Outside, OutsideFault, Part, hands_on, may_call, passes_on, shares};

use crate::client::{self, CallFault, Request, Target};
use crate::inside::Inside;
use crate::tls::{CertificateSource, Time};

/// The longest time of one call.
const MOST_TIME: Duration = Duration::from_secs(10);
/// The calls to one module at a time, and those that may wait for their turn.
const AT_ONCE: u16 = 8;
const WAITING: u16 = 32;

/// Why there is no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NoAnswer {
    /// Nothing was sent.
    #[error("the call was not sent")]
    NotSent,
    /// The call was sent; whether it took effect is unknown.
    #[error("the result of the call is unknown")]
    Unknown,
    /// The other side answered with this status of HTTP and no answer.
    #[error("the call was refused")]
    Refused(u16),
    /// What came is no answer of this operation.
    #[error("the answer cannot be read")]
    Unreadable,
}

/// The pass of a request that is handed on, with the operation that it names.
#[derive(Clone, Copy)]
pub struct PassOn<'a> {
    /// The header `wallet-pass`.
    pub pass: &'a str,
    /// The operation of the pass.
    pub operation: &'a str,
}

/// The header with the signatures of staff, and the one with their reason.
const SIGNATURES: &str = "wallet-signatures";
const REASON: &str = "wallet-reason";

tokio::task_local! {
    static WORK: OnWork;
}

/// What this program is carrying out: an operation of its own for a person, or a piece of work
/// that names a purpose. It goes with the task, never with the program.
#[derive(Clone)]
pub struct OnWork {
    operation: String,
    pass: Option<Arc<str>>,
    confirmation: Option<Arc<Value>>,
    party: Option<PartyId>,
    /// What came beside the pass of a person of the staff: the signatures and the reason.
    beside: Vec<(&'static str, Arc<str>)>,
}

/// The person whose checked pass the work in hand rests on; nothing for a job, an event or a
/// person of the staff.
#[must_use]
pub fn person() -> Option<PartyId> {
    OnWork::now()?.party
}

/// The confirmation that the request in hand carries, to be handed on with a mandate. It is
/// what the person sent, and proves nothing before its receiver has checked it.
#[must_use]
pub fn confirmation() -> Option<Value> {
    OnWork::now()?.confirmation.as_deref().cloned()
}

impl OnWork {
    /// The work of a job or of an event, under the purpose of its module.
    #[must_use]
    pub fn purpose(name: &str) -> Self {
        Self {
            operation: name.to_owned(),
            pass: None,
            confirmation: None,
            party: None,
            beside: Vec::new(),
        }
    }

    /// The work for the person whose checked pass names this operation.
    pub(crate) fn passed(operation: &str, pass: &str, party: Option<PartyId>) -> Self {
        Self {
            operation: operation.to_owned(),
            pass: Some(pass.into()),
            confirmation: None,
            party,
            beside: Vec::new(),
        }
    }

    /// With the signatures of staff that came with this request, which the modules below check
    /// again, each against its own request, and with the written reason.
    pub(crate) fn signed(mut self, signatures: Option<&str>, reason: Option<&str>) -> Self {
        let given = [(SIGNATURES, signatures), (REASON, reason)];
        let given = given
            .into_iter()
            .filter_map(|(name, text)| Some((name, text?.into())));
        self.beside = given.collect();
        self
    }

    /// The same work with this reason, which a module has kept from the person who prepared
    /// what it now carries out.
    #[must_use]
    pub fn because(mut self, reason: &str) -> Self {
        let reason = kit_request::to_base64url(reason.as_bytes());
        self.beside.retain(|(name, _)| *name != REASON);
        self.beside.push((REASON, reason.into()));
        self
    }

    /// The same work with the signatures of a change that staff have signed for what this module
    /// now carries out. The receiver compares them with its request and checks each.
    #[must_use]
    pub fn signed_by(mut self, signatures: &str) -> Self {
        self.beside.retain(|(name, _)| *name != SIGNATURES);
        if !signatures.is_empty() {
            self.beside.push((SIGNATURES, signatures.into()));
        }
        self
    }

    /// With the confirmation in the field of this request that its declaration names.
    pub(crate) fn confirmed(mut self, field: &str, request: &[u8]) -> Self {
        if !field.is_empty() {
            let mut request: Value = serde_json::from_slice(request).unwrap_or(Value::Null);
            let given = request.get_mut(field).map(Value::take);
            self.confirmation = given.map(Arc::new);
        }
        self
    }

    /// Does the work under this name.
    pub async fn during<F: Future>(self, work: F) -> F::Output {
        WORK.scope(self, work).await
    }

    /// Takes the work in hand into a task of its own. Without this the new task has none, and
    /// whatever it asks is not sent.
    pub fn taken_along<F>(work: F) -> impl Future<Output = F::Output> + Send + 'static
    where
        F: Future + Send + 'static,
    {
        let held = Self::now();
        async move {
            match held {
                Some(held) => held.during(work).await,
                None => work.await,
            }
        }
    }

    /// The work in hand, for work that leaves its task.
    #[must_use]
    pub fn now() -> Option<Self> {
        WORK.try_with(Clone::clone).ok()
    }
}

/// An operation of another module, in the words of the caller.
#[derive(Clone, Copy, Debug)]
pub struct Called {
    /// The operation with its package, such as `party.GetMasked`.
    pub name: &'static str,
    /// The module.
    pub of: Module,
    /// Whether it changes something.
    pub acts: bool,
}

/// Why an operation that was asked for has no answer.
#[derive(Debug)]
pub enum NotDone {
    /// The other module refused, with its code; nothing was carried out.
    Refused(Failure),
    /// Nothing was carried out.
    NotSent,
    /// Whether it was carried out is unknown, and where that can be read, if anybody said it.
    Unknown(Option<Unresolved>),
}

impl NotDone {
    /// Whether the other module refused with this code.
    #[must_use]
    pub fn is(&self, number: u16) -> bool {
        matches!(self, Self::Refused(failure) if failure.code().number() == number)
    }
}

/// The refusal in the body of an error. One without a code comes from the way there: only what
/// was refused before the operation began is certain.
fn refused(status: u16, body: &[u8]) -> NotDone {
    let body = serde_json::from_slice::<Value>(body).unwrap_or(Value::Null);
    let text = |name: &str| body.get(name).and_then(Value::as_str);
    let handed = text("message")
        .and_then(|said| serde_json::from_str(said).ok())
        .and_then(|said| Received::read(&said))
        .zip(text("code").and_then(Class::from_connect))
        .and_then(|(received, class)| received.handed_on(class));
    match handed {
        Some(Handed::Refused(failure)) => NotDone::Refused(failure),
        Some(Handed::Unknown(unresolved)) => NotDone::Unknown(Some(unresolved)),
        None if matches!(status, 401 | 403 | 404) => NotDone::NotSent,
        None => NotDone::Unknown(None),
    }
}

/// What one call says beside its request.
#[derive(Clone, Copy)]
pub struct Question<'a> {
    /// The operation of the calling module for which it calls.
    pub purpose: &'a str,
    /// The key of the intention, needed for every operation that changes something.
    pub key: Option<&'a UuidText>,
    /// The pass, where the register of calls has its line.
    pub pass: Option<PassOn<'a>>,
    /// The longest time.
    pub time: Duration,
}

/// A call of a person that is handed on with its own bytes.
pub(crate) struct Relayed<'a> {
    pub(crate) to: Module,
    pub(crate) operation: &'static Operation,
    /// What came beside the pass and belongs to it: signatures, assertion and approval.
    pub(crate) headers: &'a [(&'static str, &'a str)],
    pub(crate) request: &'a [u8],
}

/// The form of a UUID over the first 32 digits.
fn grouped(hex: &str) -> Option<UuidText> {
    let group = |from, to| hex.get(from..to);
    let text = format!(
        "{}-{}-4{}-8{}-{}",
        group(0, 8)?,
        group(8, 12)?,
        group(13, 16)?,
        group(17, 20)?,
        group(20, 32)?
    );
    UuidText::parse(&text).ok()
}

/// The key of one intention: the same parts give the same key, so that a repeat after a
/// lost answer has one effect.
#[must_use]
pub fn intention(parts: &[&str]) -> Option<UuidText> {
    let mut all = Vec::new();
    for part in parts {
        all.extend_from_slice(&u64::try_from(part.len()).ok()?.to_be_bytes());
        all.extend_from_slice(part.as_bytes());
    }
    let hash = digest(&SHA256, &all);
    let mut hex = String::new();
    for byte in hash.as_ref() {
        write!(hex, "{byte:02x}").ok()?;
    }
    grouped(&hex)
}

/// The key with these bytes; those that tell the kind of a UUID are set.
#[must_use]
pub fn key_of(bytes: [u8; 16]) -> Option<UuidText> {
    let mut hex = String::new();
    for byte in bytes {
        write!(hex, "{byte:02x}").ok()?;
    }
    grouped(&hex)
}

/// A question to another program goes out.
const SENDING: Boundary = Boundary::new("program.ask", "ask 1", Moment::BeforeSending);

/// The connections of one module to the modules that it asks.
pub struct Asking {
    module: Module,
    home: Home,
    source: Arc<dyn CertificateSource>,
    time: Time,
    limits: Outside,
    targets: BTreeMap<Module, Target>,
    insides: BTreeMap<Module, Inside>,
}

impl Asking {
    /// The connections of this module, which reaches nobody yet.
    #[must_use]
    pub fn new(module: Module, home: Home, source: Arc<dyn CertificateSource>, time: Time) -> Self {
        Self {
            module,
            home,
            source,
            time,
            limits: Outside::default(),
            targets: BTreeMap::new(),
            insides: BTreeMap::new(),
        }
    }

    /// Adds a module that this program serves itself.
    #[must_use]
    pub fn beside(mut self, to: Module, inside: Inside, service: &'static str) -> Self {
        let nowhere = SocketAddr::from(([127, 0, 0, 1], 0));
        self.insides.insert(to, inside);
        self.reaching(to, nowhere, service)
    }

    /// Adds the program of a module; one without a part is not added.
    #[must_use]
    pub fn reaching(mut self, to: Module, address: SocketAddr, service: &'static str) -> Self {
        let Some(part) = Part::home(to) else {
            return self;
        };
        let target = Target {
            part,
            address,
            service,
            boundaries: Boundaries::default(),
        };
        self.limits = self.limits.with(to.name(), AT_ONCE, WAITING, MOST_TIME);
        self.targets.insert(to, target);
        self
    }

    /// Asks `O` of the module `to`.
    ///
    /// # Errors
    /// See [`NoAnswer`]. Nothing is sent to a module that the call table does not name, for
    /// a change without a key, or with a pass without its line in the register of calls.
    pub async fn ask<O: Declared>(
        &self,
        to: Module,
        request: &O::Request,
        question: Question<'_>,
    ) -> Result<O::Answer, NoAnswer> {
        let operation = O::OPERATION;
        let called = Called {
            name: operation.full_name,
            of: to,
            acts: operation.effect != Effect::Reads,
        };
        let passed = question
            .pass
            .is_none_or(|on| hands_on(on.operation, called.name));
        if !passed {
            return Err(NoAnswer::NotSent);
        }
        if let Some(target) = self.targets.get(&to) {
            target.boundaries.step_boundary(SENDING);
        }
        let answer = self.send(called, &request.write(), question).await?;
        if answer.status != 200 {
            return Err(NoAnswer::Refused(answer.status));
        }
        let value: Value =
            serde_json::from_slice(&answer.body).map_err(|_| NoAnswer::Unreadable)?;
        O::Answer::accept(value).map_err(|_| NoAnswer::Unreadable)
    }

    /// Asks this operation for the work in hand ([`OnWork`]): for a person with the pass, and
    /// a change only where the register of calls names it for the operation of the pass
    /// (`ARC-087`); otherwise with the purpose of the work (`ARC-088`). Without work in hand
    /// nothing is sent.
    ///
    /// # Errors
    /// See [`NotDone`]. An answer that cannot be read leaves the outcome unknown.
    pub async fn call(
        &self,
        called: Called,
        key: Option<&UuidText>,
        body: &Value,
        time: Duration,
    ) -> Result<Value, NotDone> {
        let work = OnWork::now().ok_or(NotDone::NotSent)?;
        let shared = shares(self.module, called.of, called.name);
        let pass = work.pass.as_deref().filter(|_| !shared);
        let pass = pass.map(|pass| PassOn {
            pass,
            operation: &work.operation,
        });
        if pass.is_some() && called.acts && !hands_on(&work.operation, called.name) {
            return Err(NotDone::NotSent);
        }
        let question = Question {
            purpose: &work.operation,
            key,
            pass,
            time,
        };
        if let Some(target) = self.targets.get(&called.of) {
            target.boundaries.step_boundary(SENDING);
        }
        let answer = self.send(called, body, question).await;
        let answer = answer.map_err(|fault| match fault {
            NoAnswer::NotSent => NotDone::NotSent,
            _ => NotDone::Unknown(None),
        })?;
        if answer.status != 200 {
            return Err(refused(answer.status, &answer.body));
        }
        serde_json::from_slice(&answer.body).map_err(|_| NotDone::Unknown(None))
    }

    /// Hands a call of a person on, where the table of calls that are passed on has its line.
    pub(crate) async fn relay(
        &self,
        relayed: Relayed<'_>,
        question: Question<'_>,
    ) -> Result<client::Answer, NoAnswer> {
        let operation = relayed.operation;
        let keyed = !operation.changes() || question.key.is_some();
        let own = question
            .pass
            .is_some_and(|on| on.operation == operation.full_name);
        if !passes_on(self.module, operation.full_name) || !keyed || !own {
            return Err(NoAnswer::NotSent);
        }
        let body = relayed.request;
        // The person calls, not this module: it states no name and no purpose of its own.
        let as_whom = (None, relayed.headers);
        self.sent(relayed.to, operation.name, body, question, as_whom)
            .await
    }

    /// Sends one request within the call table and the limits of the called module.
    async fn send(
        &self,
        called: Called,
        request: &Value,
        question: Question<'_>,
    ) -> Result<client::Answer, NoAnswer> {
        let to = called.of;
        let (package, name) = called.name.split_once('.').ok_or(NoAnswer::NotSent)?;
        let keyed = !called.acts || question.key.is_some();
        // An operation of a shared interface is called by its full name at every module that
        // has it, and never for a person.
        let shared = shares(self.module, to, called.name);
        let own = package == to.package() && may_call(self.module, to);
        if !(own || shared && question.pass.is_none()) || !keyed {
            return Err(NoAnswer::NotSent);
        }
        let name = if shared { called.name } else { name };
        let body = serde_json::to_vec(request).map_err(|_| NoAnswer::NotSent)?;
        // What belongs to a pass goes with it and never without it.
        let work = question.pass.and_then(|_| OnWork::now());
        let beside = work.as_ref().map_or(&[][..], |work| &work.beside);
        let beside: Vec<(&str, &str)> =
            beside.iter().map(|(name, text)| (*name, &**text)).collect();
        let as_whom = (Some(self.module), beside.as_slice());
        self.sent(to, name, &body, question, as_whom).await
    }

    async fn sent(
        &self,
        to: Module,
        name: &str,
        body: &[u8],
        question: Question<'_>,
        (module, more): (Option<Module>, &[(&str, &str)]),
    ) -> Result<client::Answer, NoAnswer> {
        let target = self.targets.get(&to).ok_or(NoAnswer::NotSent)?;
        let mut headers = more.to_vec();
        if let Some(key) = question.key {
            headers.push(("wallet-key", key.as_str()));
        }
        if let Some(on) = question.pass {
            headers.push(("wallet-pass", on.pass));
        }
        let wire = Request {
            operation: name,
            module,
            purpose: module.map_or("", |_| question.purpose),
            body,
            time: question.time.min(MOST_TIME),
            headers: &headers,
        };
        let call = async {
            if let Some(inside) = self.insides.get(&to) {
                return client::call_inside(inside, target, wire).await;
            }
            let (source, time) = (self.source.clone(), self.time.clone());
            client::call(source, self.home, target, wire, time).await
        };
        match self.limits.call(to.name(), call).await {
            Ok(Ok(answer)) => Ok(answer),
            Ok(Err(CallFault::Unknown)) | Err(OutsideFault::Unknown) => Err(NoAnswer::Unknown),
            Ok(Err(CallFault::NotSent)) | Err(OutsideFault::NotListed | OutsideFault::Full) => {
                Err(NoAnswer::NotSent)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]

    use kit_errors::{GeneralError, Outward, UnknownCode};
    use serde_json::json;

    use super::*;

    fn body(outward: &Outward) -> Vec<u8> {
        let class = outward.class().connect();
        let said = outward.to_json().to_string();
        json!({"code": class, "message": said}).to_string().into()
    }

    // Verifies: ARC-004.
    #[test]
    fn a_refusal_keeps_its_code_and_silence_is_no_refusal() {
        let failure = Failure::from(GeneralError::KeyReused);
        let sent = body(&Outward::refusal(&failure, "t"));
        let NotDone::Refused(read) = refused(409, &sent) else {
            panic!("no refusal");
        };
        assert_eq!(
            (read.code(), read.class()),
            (failure.code(), failure.class())
        );
        assert_eq!(read.retry(), failure.retry());
        assert!(NotDone::Refused(read).is(7));
        let movement = kit_ids::MovementId::parse("mov_01kd2ta000ephs4d2pf28aqkff").unwrap();
        let unresolved = Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, movement);
        let open = refused(504, &body(&Outward::unresolved(&unresolved, "t")));
        assert!(matches!(open, NotDone::Unknown(Some(u)) if u.to_read() == movement.into()));
        assert!(matches!(
            refused(403, b"{\"code\":\"x\"}"),
            NotDone::NotSent
        ));
        for body in ["", "{}", "{\"code\":\"internal\",\"message\":\"WLT-0007\"}"] {
            assert!(matches!(
                refused(500, body.as_bytes()),
                NotDone::Unknown(None)
            ));
        }
        let unknown = json!({"code": "aborted", "message": "{\"code\":\"WLT-9999\"}"});
        let unknown = refused(409, unknown.to_string().as_bytes());
        assert!(matches!(unknown, NotDone::Unknown(None)));
    }

    // Verifies: ARC-087, ARC-088.
    #[tokio::test]
    async fn work_in_hand_goes_with_its_task_and_ends_with_it() {
        assert!(OnWork::now().is_none());
        let named = OnWork::purpose("lending.RunDayEnd").during(async {
            let inner = OnWork::passed("transfer.CreateSchedule", "pass", None)
                .confirmed("confirmation", b"{\"confirmation\":{\"key\":\"k\"}}")
                .during(async {
                    assert_eq!(confirmation(), Some(json!({"key": "k"})));
                    OnWork::now()
                });
            let inner = inner.await.unwrap();
            assert_eq!(inner.pass.as_deref(), Some("pass"));
            OnWork::now().unwrap()
        });
        let named = named.await;
        assert_eq!(
            (named.operation.as_str(), named.pass),
            ("lending.RunDayEnd", None)
        );
        assert!(OnWork::now().is_none());
    }
}
