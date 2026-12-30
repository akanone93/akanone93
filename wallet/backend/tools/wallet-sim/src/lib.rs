// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The external systems behind the gate, played (contract §9): instances with a simulated
//! clock and a seed, scenarios that act only on requests that match them, and a record of
//! every request that is written before the request is read. The same seed, clock and
//! requests give the same answers.

mod events;
mod scenario;
mod system;
mod types;

use std::collections::{BTreeMap, BTreeSet};

use aws_lc_rs::digest::{SHA256, digest};
use serde_json::{Value, json};

pub use events::{Callback, redelivery_ms};
pub use scenario::Scenario;
pub use system::PaymentView;
pub use types::{TYPES, TypeTable};

/// The longest request that is read; a longer one is recorded and refused.
pub const REQUEST_BYTES: usize = 1 << 20;
/// The shared instance, whose clock nobody moves.
pub const DEFAULT: &str = "default";

/// Which requests a scenario acts on; at least one value is named.
#[derive(Debug, Clone, Default)]
pub struct Match {
    /// The request key.
    pub request_key: Option<String>,
    /// The account or phone of the destination.
    pub account: Option<String>,
    /// The operation, which alone does not match.
    pub operation: Option<String>,
}

impl Match {
    fn fits(&self, request: &Value) -> bool {
        let is = |wanted: &Option<String>, field: &str| {
            wanted
                .as_ref()
                .is_none_or(|w| request.get(field).and_then(Value::as_str) == Some(w))
        };
        is(&self.request_key, "ref") && is(&self.account, "to") && is(&self.operation, "op")
    }
}

/// Why the control interface refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlFault {
    /// No such instance.
    NoInstance,
    /// An instance with this name exists.
    Exists,
    /// A scenario without a match.
    NoMatch,
    /// Not on the shared instance.
    Shared,
}

/// One request as it arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrival {
    /// Simulated time.
    pub at_ms: u64,
    /// Number of the connection.
    pub connection: u64,
    /// Who sent it.
    pub sender: String,
    /// Size in bytes.
    pub size: usize,
    /// SHA-256.
    pub sha256: [u8; 32],
    /// The bytes, at most [`REQUEST_BYTES`] of them.
    pub bytes: Vec<u8>,
}

/// What comes back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// Nothing was taken.
    ConnectionRefused,
    /// The connection broke after the request.
    Broken,
    /// Nothing comes.
    Nothing,
    /// An answer after this time.
    Answer {
        /// Delay in milliseconds.
        after_ms: u64,
        /// Status of the protocol.
        status: u16,
        /// The bytes.
        body: Vec<u8>,
    },
}

#[derive(Debug, Default)]
struct Instance {
    seed: u64,
    now_ms: u64,
    record: Vec<Arrival>,
    scenarios: Vec<(u64, Match, Scenario, u32)>,
    payments: BTreeMap<String, system::Payment>,
    holds: BTreeMap<String, String>,
    /// Numbers that were entered as reported for fraud.
    reported: BTreeMap<String, String>,
    events: events::Queue,
    /// How often a passing scenario has acted on a request key.
    acted: BTreeMap<String, u32>,
    /// Answers that the next requests get, whatever they ask.
    forced: Vec<(u16, Vec<u8>)>,
    /// How many of the next requests are lost without being read.
    dropped: u32,
    /// The only credentials taken, if any are demanded.
    credentials: Vec<String>,
    /// `limited` or `down`; empty is `ok`.
    state: String,
    files: BTreeSet<(String, [u8; 32])>,
    next: u64,
}

/// The simulator. Its clock moves only when it is told.
#[derive(Debug, Default)]
pub struct Simulator {
    instances: BTreeMap<String, Instance>,
}

/// The number that the last four digits `99NN` of a selector name.
fn special(selector: &str) -> Option<Scenario> {
    let tail = selector.get(selector.len().checked_sub(4)?..)?;
    Scenario::numbered(tail.strip_prefix("99")?.parse().ok()?)
}

fn answer(body: &Value) -> Reply {
    with_status(200, body)
}

fn with_status(status: u16, body: &Value) -> Reply {
    Reply::Answer {
        after_ms: 0,
        status,
        body: body.to_string().into_bytes(),
    }
}

impl Simulator {
    /// A simulator with the shared instance.
    #[must_use]
    pub fn new(start_ms: u64) -> Self {
        let mut sim = Self::default();
        let shared = Instance {
            now_ms: start_ms,
            ..Instance::default()
        };
        sim.instances.insert(DEFAULT.to_owned(), shared);
        sim
    }

    fn instance(&mut self, name: &str) -> Result<&mut Instance, ControlFault> {
        self.instances.get_mut(name).ok_or(ControlFault::NoInstance)
    }

    /// `CreateInstance`.
    ///
    /// # Errors
    /// [`ControlFault::Exists`].
    pub fn create(&mut self, name: &str, seed: u64, start_ms: u64) -> Result<(), ControlFault> {
        if self.instances.contains_key(name) {
            return Err(ControlFault::Exists);
        }
        let made = Instance {
            seed,
            now_ms: start_ms,
            ..Instance::default()
        };
        self.instances.insert(name.to_owned(), made);
        Ok(())
    }

    /// `InstallScenario`: it takes precedence over a special value.
    ///
    /// # Errors
    /// [`ControlFault::NoMatch`] without a request key or an account.
    pub fn install(
        &mut self,
        instance: &str,
        matching: Match,
        scenario: Scenario,
        times: u32,
    ) -> Result<u64, ControlFault> {
        if matching.request_key.is_none() && matching.account.is_none() {
            return Err(ControlFault::NoMatch);
        }
        let found = self.instance(instance)?;
        found.next = found.next.saturating_add(1);
        found
            .scenarios
            .push((found.next, matching, scenario, times));
        Ok(found.next)
    }

    /// `RemoveScenario`.
    ///
    /// # Errors
    /// [`ControlFault::NoInstance`].
    pub fn remove(&mut self, instance: &str, id: u64) -> Result<(), ControlFault> {
        self.instance(instance)?.scenarios.retain(|s| s.0 != id);
        Ok(())
    }

    /// `AdvanceClock`: everything due until then happens, in order. A callback that is not
    /// acknowledged comes again.
    ///
    /// # Errors
    /// [`ControlFault::Shared`] on the shared instance.
    pub fn advance(&mut self, instance: &str, by_ms: u64) -> Result<Vec<Callback>, ControlFault> {
        if instance == DEFAULT {
            return Err(ControlFault::Shared);
        }
        let found = self.instance(instance)?;
        found.now_ms = found.now_ms.saturating_add(by_ms);
        Ok(found.events.due(found.now_ms, found.seed))
    }

    /// The part `connector` has stored the message; it does not come again.
    ///
    /// # Errors
    /// [`ControlFault::NoInstance`].
    pub fn acknowledge(&mut self, instance: &str, id: &str) -> Result<(), ControlFault> {
        self.instance(instance)?.events.acknowledge(id);
        Ok(())
    }

    /// `SendCallback`: a message of this name and content, due now.
    ///
    /// # Errors
    /// [`ControlFault::NoInstance`].
    pub fn send_callback(
        &mut self,
        instance: &str,
        name: &str,
        content: &Value,
    ) -> Result<(), ControlFault> {
        let found = self.instance(instance)?;
        let mut body = content.clone();
        if let Some(fields) = body.as_object_mut() {
            fields.insert("name".to_owned(), name.into());
        }
        found.events.push(found.now_ms, body.to_string());
        Ok(())
    }

    /// The key with which the callbacks of an instance are signed.
    ///
    /// # Errors
    /// [`ControlFault::NoInstance`].
    pub fn callback_key(&self, instance: &str) -> Result<Vec<u8>, ControlFault> {
        let found = self.instances.get(instance);
        found
            .map(|i| events::key(i.seed))
            .ok_or(ControlFault::NoInstance)
    }

    /// The next request is answered with these bytes and nothing is executed.
    ///
    /// # Errors
    /// [`ControlFault::NoInstance`].
    pub fn force(&mut self, instance: &str, status: u16, body: &[u8]) -> Result<(), ControlFault> {
        let found = self.instance(instance)?;
        found.forced.push((status, body.to_vec()));
        Ok(())
    }

    /// The connection breaks for the next requests, which are not carried out.
    ///
    /// # Errors
    /// [`ControlFault::NoInstance`].
    pub fn lose(&mut self, instance: &str, count: u32) -> Result<(), ControlFault> {
        self.instance(instance)?.dropped = count;
        Ok(())
    }

    /// The external system takes only these credentials from now on.
    ///
    /// # Errors
    /// [`ControlFault::NoInstance`].
    pub fn demand(&mut self, instance: &str, values: Vec<String>) -> Result<(), ControlFault> {
        self.instance(instance)?.credentials = values;
        Ok(())
    }

    /// `ok`, `limited` or `down`.
    ///
    /// # Errors
    /// [`ControlFault::NoInstance`].
    pub fn set_state(&mut self, instance: &str, state: &str) -> Result<(), ControlFault> {
        state.clone_into(&mut self.instance(instance)?.state);
        Ok(())
    }

    /// A file that the gate puts there. The same name with the same bytes is one file.
    ///
    /// # Errors
    /// [`ControlFault::NoInstance`].
    pub fn receive_file(
        &mut self,
        instance: &str,
        sender: &str,
        name: &str,
        bytes: &[u8],
    ) -> Result<(), ControlFault> {
        let found = self.instance(instance)?;
        let sha256 = found.arrived(sender, bytes);
        found.files.insert((name.to_owned(), sha256));
        Ok(())
    }

    /// How many files have been put there.
    #[must_use]
    pub fn delivered_files(&self, instance: &str) -> usize {
        self.instances.get(instance).map_or(0, |i| i.files.len())
    }

    /// What the external system holds about a reference.
    #[must_use]
    pub fn payment(&self, instance: &str, reference: &str) -> Option<PaymentView> {
        self.instances.get(instance)?.view(reference)
    }

    /// Its statement of the payments made in one currency, as a file.
    #[must_use]
    pub fn statement(&self, instance: &str, number: u64, currency: &str) -> Vec<u8> {
        let found = self.instances.get(instance);
        found.map_or_else(Vec::new, |i| i.statement(number, currency))
    }

    /// `ListRequests`: what arrived, also what was refused.
    ///
    /// # Errors
    /// [`ControlFault::NoInstance`].
    pub fn requests(&self, instance: &str) -> Result<&[Arrival], ControlFault> {
        let found = self.instances.get(instance);
        found
            .map(|i| i.record.as_slice())
            .ok_or(ControlFault::NoInstance)
    }

    /// How many holds stand.
    #[must_use]
    pub fn holds(&self, instance: &str) -> usize {
        self.instances.get(instance).map_or(0, |i| i.holds.len())
    }

    /// How many payments the external system has made.
    #[must_use]
    pub fn executed(&self, instance: &str) -> usize {
        let found = self.instances.get(instance);
        found.map_or(0, |i| i.payments.values().filter(|p| p.stands()).count())
    }

    /// Takes one request. It is recorded before anything of it is read.
    ///
    /// # Errors
    /// [`ControlFault::NoInstance`].
    pub fn receive(
        &mut self,
        instance: &str,
        sender: &str,
        bytes: &[u8],
    ) -> Result<Reply, ControlFault> {
        let found = self.instance(instance)?;
        found.arrived(sender, bytes);
        if found.dropped > 0 {
            found.dropped = found.dropped.saturating_sub(1);
            return Ok(Reply::Broken);
        }
        if let Some((status, body)) = (!found.forced.is_empty()).then(|| found.forced.remove(0)) {
            return Ok(Reply::Answer {
                after_ms: 0,
                status,
                body,
            });
        }
        let request = (bytes.len() <= REQUEST_BYTES)
            .then(|| serde_json::from_slice::<Value>(bytes).ok())
            .flatten();
        Ok(match request {
            // Nothing that is live is ever taken, whatever anyone says (`CNX-092`).
            Some(r) if r.get("env").and_then(Value::as_str) == Some("live") => {
                answer(&json!({"status": "WRONG_CONNECTOR"}))
            }
            Some(r) => found.handle(&r),
            None => answer(&json!({"status": "NO", "code": "FF01"})),
        })
    }
}

impl Instance {
    /// Writes down what arrived before anything reads it.
    fn arrived(&mut self, sender: &str, bytes: &[u8]) -> [u8; 32] {
        let mut sha256 = [0; 32];
        sha256.copy_from_slice(digest(&SHA256, bytes).as_ref());
        self.next = self.next.saturating_add(1);
        self.record.push(Arrival {
            at_ms: self.now_ms,
            connection: self.next,
            sender: sender.to_owned(),
            size: bytes.len(),
            sha256,
            bytes: bytes.iter().take(REQUEST_BYTES).copied().collect(),
        });
        sha256
    }
}
