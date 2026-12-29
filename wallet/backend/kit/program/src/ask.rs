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
use kit_contract::{Declared, Effect, Module, UuidText, Value, Wire};
use kit_flow::Boundaries;
use kit_request::{Home, Outside, OutsideFault, Part, may_call, registered};

use crate::client::{self, CallFault, Request, Target};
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

/// The connections of one module to the modules that it asks.
pub struct Asking {
    module: Module,
    home: Home,
    source: Arc<dyn CertificateSource>,
    time: Time,
    limits: Outside,
    targets: BTreeMap<Module, Target>,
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
        }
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
        let target = self.targets.get(&to).ok_or(NoAnswer::NotSent)?;
        let package = operation.full_name.split_once('.').map(|(name, _)| name);
        let keyed = operation.effect == Effect::Reads || question.key.is_some();
        let passed = question
            .pass
            .is_none_or(|on| registered(on.operation, operation.full_name));
        if package != Some(to.package()) || !may_call(self.module, to) || !keyed || !passed {
            return Err(NoAnswer::NotSent);
        }
        let mut headers = Vec::new();
        if let Some(key) = question.key {
            headers.push(("wallet-key", key.as_str()));
        }
        if let Some(on) = question.pass {
            headers.push(("wallet-pass", on.pass));
        }
        let body = serde_json::to_vec(&request.write()).map_err(|_| NoAnswer::NotSent)?;
        let wire = Request {
            operation: operation.name,
            module: Some(self.module),
            purpose: question.purpose,
            body: &body,
            time: question.time.min(MOST_TIME),
            headers: &headers,
        };
        let call = client::call(
            self.source.clone(),
            self.home,
            target,
            wire,
            self.time.clone(),
        );
        let answer = match self.limits.call(to.name(), call).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(CallFault::Unknown)) | Err(OutsideFault::Unknown) => {
                return Err(NoAnswer::Unknown);
            }
            Ok(Err(CallFault::NotSent)) | Err(OutsideFault::NotListed | OutsideFault::Full) => {
                return Err(NoAnswer::NotSent);
            }
        };
        if answer.status != 200 {
            return Err(NoAnswer::Refused(answer.status));
        }
        let value: Value =
            serde_json::from_slice(&answer.body).map_err(|_| NoAnswer::Unreadable)?;
        O::Answer::accept(value).map_err(|_| NoAnswer::Unreadable)
    }
}
