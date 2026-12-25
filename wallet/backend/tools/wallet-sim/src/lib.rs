// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The external systems behind the gate, played (contract §9): instances with a simulated
//! clock and a seed, scenarios that act only on requests that match them, and a record of
//! every request that is written before the request is read. The same seed, clock and
//! requests give the same answers.

mod types;

use std::collections::BTreeMap;

use aws_lc_rs::digest::{SHA256, digest};
use serde_json::{Value, json};

pub use types::{TYPES, TypeTable};

/// The longest request that is read; a longer one is recorded and refused.
pub const REQUEST_BYTES: usize = 1 << 20;
/// The shared instance, whose clock nobody moves.
pub const DEFAULT: &str = "default";

/// What a scenario does (§9.1, §9.2). One that is not here cannot be installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    /// Correct and immediate.
    Normal,
    /// Correct after three seconds.
    Slow,
    /// Never answers; nothing is executed.
    Silent,
    /// Executes, then breaks the connection.
    LoseAnswer,
    /// Accepted, finished five seconds later with a callback.
    LaterDone,
    /// Accepted, refused five seconds later with a callback.
    LaterRefused,
    /// Refused with the first code of the type.
    Refuse,
    /// The final callback three times.
    RepeatCallback,
    /// One minor unit more in answer, callback and enquiry.
    WrongAmount,
    /// Busy twice, then normal.
    Busy,
    /// The connection is refused twice, then it works.
    RefuseConnection,
    /// A code that no table knows.
    UnmappedCode,
    /// Executes and answers what cannot be read.
    Garbled,
    /// Accepted and executed, no callback.
    Forget,
    /// Executes and answers "refused".
    SaysRefused,
    /// Answers "done" and has executed nothing.
    SaysDone,
    /// Answers with the reference of another payment.
    OtherReference,
    /// An answer of 100 MB.
    HostileContent,
}

impl Scenario {
    /// The scenario of a special value (§9.3).
    #[must_use]
    pub const fn numbered(number: u8) -> Option<Self> {
        Some(match number {
            0 => Self::Normal,
            1 => Self::Slow,
            2 => Self::Silent,
            3 => Self::LoseAnswer,
            4 => Self::LaterDone,
            5 => Self::LaterRefused,
            6 => Self::Refuse,
            7 => Self::RepeatCallback,
            10 => Self::WrongAmount,
            11 => Self::Busy,
            12 => Self::RefuseConnection,
            13 => Self::UnmappedCode,
            14 => Self::Garbled,
            15 => Self::Forget,
            _ => return None,
        })
    }

    /// How often it acts before the request is handled normally.
    const fn passing(self) -> Option<u32> {
        match self {
            Self::Busy | Self::RefuseConnection => Some(2),
            _ => None,
        }
    }
}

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
}

/// A message that the external system sends by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Callback {
    /// When it is due.
    pub due_ms: u64,
    /// Its content.
    pub body: String,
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
        /// The bytes.
        body: Vec<u8>,
    },
}

#[derive(Debug, Clone)]
struct Payment {
    amount: String,
    external_ref: String,
    refused: bool,
    final_at_ms: u64,
}

#[derive(Debug, Default)]
struct Instance {
    seed: u64,
    now_ms: u64,
    record: Vec<Arrival>,
    scenarios: Vec<(u64, Match, Scenario, u32)>,
    payments: BTreeMap<String, Payment>,
    callbacks: Vec<Callback>,
    /// How often a passing scenario has acted on a request key.
    acted: BTreeMap<String, u32>,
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
    Reply::Answer {
        after_ms: 0,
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

    /// `AdvanceClock`: everything due until then happens, in order.
    ///
    /// # Errors
    /// [`ControlFault::Shared`] on the shared instance.
    pub fn advance(&mut self, instance: &str, by_ms: u64) -> Result<Vec<Callback>, ControlFault> {
        if instance == DEFAULT {
            return Err(ControlFault::Shared);
        }
        let found = self.instance(instance)?;
        found.now_ms = found.now_ms.saturating_add(by_ms);
        let now = found.now_ms;
        found.callbacks.sort_by_key(|c| c.due_ms);
        let due = found.callbacks.partition_point(|c| c.due_ms <= now);
        Ok(found.callbacks.drain(..due).collect())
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

    /// How many payments the external system has made.
    #[must_use]
    pub fn executed(&self, instance: &str) -> usize {
        let found = self.instances.get(instance);
        found.map_or(0, |i| i.payments.values().filter(|p| !p.refused).count())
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
        let mut sha256 = [0; 32];
        sha256.copy_from_slice(digest(&SHA256, bytes).as_ref());
        found.next = found.next.saturating_add(1);
        found.record.push(Arrival {
            at_ms: found.now_ms,
            connection: found.next,
            sender: sender.to_owned(),
            size: bytes.len(),
            sha256,
        });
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
    fn scenario(&mut self, request: &Value) -> Scenario {
        let installed = self
            .scenarios
            .iter_mut()
            .find(|s| s.3 > 0 && s.1.fits(request));
        let chosen = if let Some(found) = installed {
            found.3 = found.3.saturating_sub(1);
            found.2
        } else {
            let selector = request.get("to").and_then(Value::as_str).and_then(special);
            let amount = || request.get("amt").and_then(Value::as_str).and_then(special);
            selector.or_else(amount).unwrap_or(Scenario::Normal)
        };
        let Some(times) = chosen.passing() else {
            return chosen;
        };
        let key = request
            .get("ref")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let seen = self.acted.entry(key).or_default();
        *seen = seen.saturating_add(1);
        if *seen <= times {
            chosen
        } else {
            Scenario::Normal
        }
    }

    fn handle(&mut self, request: &Value) -> Reply {
        let text = |field: &str| {
            request
                .get(field)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        let (op, key) = (text("op"), text("ref"));
        let Some(table) = TYPES.iter().find(|t| t.name == text("type")) else {
            return answer(&json!({"status": "NO", "code": "FF01"}));
        };
        if op == "GetOutcome" {
            return self.enquired(key);
        }
        if !table.operations.contains(&op) || key.is_empty() {
            return answer(&json!({"status": "NO", "code": table.refusal}));
        }
        // The same request key finds what it did before and does nothing twice.
        if self.payments.contains_key(key) {
            return self.enquired(key);
        }
        let scenario = self.scenario(request);
        self.run(table, request, scenario)
    }

    fn enquired(&self, key: &str) -> Reply {
        let Some(payment) = self.payments.get(key) else {
            return answer(&json!({"status": "ABSENT"}));
        };
        let status = if payment.final_at_ms > self.now_ms {
            "ACCEPTED"
        } else if payment.refused {
            "NO"
        } else {
            "OK"
        };
        answer(
            &json!({"status": status, "id": payment.external_ref, "amt": payment.amount,
            "ref": key}),
        )
    }

    fn run(&mut self, table: &TypeTable, request: &Value, scenario: Scenario) -> Reply {
        let text = |field: &str| {
            request
                .get(field)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let (key, amount) = (text("ref"), text("amt"));
        let code = |code: &str| answer(&json!({"status": "NO", "code": code}));
        match scenario {
            Scenario::RefuseConnection => return Reply::ConnectionRefused,
            Scenario::Silent => return Reply::Nothing,
            Scenario::Busy => return code("BUSY"),
            Scenario::Refuse => return code(table.refusal),
            Scenario::UnmappedCode => return code("ZZ99"),
            _ => {}
        }
        let shown = match scenario {
            Scenario::WrongAmount => amount
                .parse::<u64>()
                .map_or_else(|_| amount.clone(), |a| a.saturating_add(1).to_string()),
            _ => amount,
        };
        self.next = self.next.saturating_add(1);
        let external_ref = format!("SIM-{}-{}", self.seed, self.next);
        let later = matches!(scenario, Scenario::LaterDone | Scenario::LaterRefused);
        let final_at_ms = self.now_ms.saturating_add(if later { 5_000 } else { 0 });
        let refused = scenario == Scenario::LaterRefused;
        if scenario != Scenario::SaysDone {
            let made = Payment {
                amount: shown.clone(),
                external_ref: external_ref.clone(),
                refused,
                final_at_ms,
            };
            self.payments.insert(key.clone(), made);
        }
        let status = if refused { "NO" } else { "OK" };
        let last = json!({"status": status, "id": external_ref, "amt": shown, "ref": key});
        let callbacks = match scenario {
            Scenario::LaterDone | Scenario::LaterRefused => 1,
            Scenario::RepeatCallback => 3,
            _ => 0,
        };
        for _ in 0..callbacks {
            self.callbacks.push(Callback {
                due_ms: final_at_ms,
                body: last.to_string(),
            });
        }
        let mut body = json!({"status": "OK", "id": external_ref, "amt": shown,
            "ccy": request.get("ccy"), "to": request.get("to"), "ref": key});
        match scenario {
            Scenario::LoseAnswer => return Reply::Broken,
            Scenario::LaterDone | Scenario::LaterRefused | Scenario::Forget => {
                body = json!({"status": "ACCEPTED", "id": external_ref});
            }
            Scenario::Garbled => {
                return Reply::Answer {
                    after_ms: 0,
                    body: b"\x00{".to_vec(),
                };
            }
            Scenario::SaysRefused => return code(table.refusal),
            Scenario::OtherReference => {
                if let Some(named) = body.get_mut("ref") {
                    *named = "another".into();
                }
            }
            Scenario::HostileContent => {
                return Reply::Answer {
                    after_ms: 0,
                    body: vec![b'['; 100 << 20],
                };
            }
            _ => {}
        }
        Reply::Answer {
            after_ms: if scenario == Scenario::Slow { 3_000 } else { 0 },
            body: body.to_string().into_bytes(),
        }
    }
}
