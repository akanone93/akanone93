// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The gate as the suite drives it, and a gate that keeps the rules of §3.1 and §8.5 until the
//! gate of the wallet system takes its place behind the same trait. It trusts nothing that the
//! program says: every place it checks is the registered one.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use aws_lc_rs::digest::{SHA256, digest};
use kit_connector::{
    ANSWER_BYTES, Call, Detail, Enquiry, Gate, Manifest, Message, OperationDecl, Sent, Trust,
    strict,
};
use serde_json::{Map, Value};
use wallet_sim::Reply;

use crate::external::{Shared, lock};

/// The place of the credential. A message must leave it empty.
const CREDENTIAL: &str = "authorization";
/// The places of money of every registration without money.
const MONEY: [&str; 3] = ["amt", "ccy", "to"];

/// What a gate is started with.
pub struct GateSetup {
    /// The registered manifest.
    pub manifest: Manifest,
    /// The connector.
    pub connector_id: String,
    /// The keys and names with which statements are proven.
    pub trust: Trust,
    /// The external system behind it.
    pub system: Shared,
    /// The first credential.
    pub credential: String,
}

/// A step of a change of a credential (§8.1).
#[derive(Debug, Clone)]
pub enum CredentialAction {
    /// A second value is made ready.
    Prepare(String),
    /// It becomes the one in use.
    Switch,
    /// The former one is in use again.
    TakeBack,
    /// The one not in use is destroyed.
    End,
}

/// What a stop order covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StopScope {
    /// The way out.
    Exit,
    /// The connector.
    Connector,
    /// The cell.
    Cell,
}

/// Instruction and permit of each line of a payment file.
pub type FileStatements = [(String, String)];

/// A gate under test. All instances of one gate share their memory.
pub trait GateUnderTest: Gate + Send {
    /// Takes bytes that somebody else than the program may have made.
    fn raw(&mut self, call: &Call<'_>, body: &[u8]) -> Sent;
    /// `PutFile`: every line is compared with its permit before anything leaves.
    fn put_file(&mut self, name: &str, bytes: &[u8], lines: &FileStatements, now_ms: u64) -> Sent;
    /// A stop order, or its lifting.
    fn stop(&mut self, scope: StopScope, stopped: bool);
    /// `ChangeCredential`; gives the values the gate now holds.
    fn credential(&mut self, action: CredentialAction) -> Vec<String>;
    /// Another instance of the same gate.
    fn instance(&self) -> Box<dyn GateUnderTest>;
    /// Hashes of each message that was sent and of its answer, as the gate signs them.
    fn records(&self) -> Vec<([u8; 32], Option<[u8; 32]>)>;
    /// The originals kept for the watch.
    fn originals(&self) -> Vec<Vec<u8>>;
}

#[derive(Default)]
struct Memory {
    used: BTreeSet<[u8; 32]>,
    /// Number and amounts of each operation in a minute.
    minutes: BTreeMap<(String, u64), (u32, BTreeMap<String, u64>)>,
    stopped: BTreeSet<StopScope>,
    current: String,
    other: Option<String>,
    records: Vec<([u8; 32], Option<[u8; 32]>)>,
    originals: Vec<Vec<u8>>,
}

struct Registration {
    manifest: Manifest,
    connector_id: String,
    trust: Trust,
    system: Shared,
}

/// A message that may leave, with the hash of its permit where it moves money.
type Admitted = (Map<String, Value>, Option<[u8; 32]>);

/// The reference gate.
#[derive(Clone)]
pub struct ReferenceGate {
    registration: Arc<Registration>,
    memory: Arc<Mutex<Memory>>,
}

/// What a message without money is registered as.
struct Rule<'a> {
    declared: Option<&'a OperationDecl>,
    operation: &'a str,
}

fn hashed(bytes: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    out.copy_from_slice(digest(&SHA256, bytes).as_ref());
    out
}

fn text<'a>(body: &'a Map<String, Value>, place: &str) -> Option<&'a str> {
    body.get(place).and_then(Value::as_str)
}

/// A request without money: every fixed place holds its value and no place of money is filled.
fn without_money(rule: &Rule<'_>, body: &Map<String, Value>) -> bool {
    match rule.declared {
        Some(declared) => {
            let fixed = declared.fixed.iter();
            let right = !declared.fixed.is_empty()
                && fixed.into_iter().all(|(p, v)| text(body, p) == Some(*v));
            right && declared.absent.iter().all(|p| !body.contains_key(*p))
        }
        None => {
            text(body, "op") == Some(rule.operation) && MONEY.iter().all(|p| !body.contains_key(*p))
        }
    }
}

impl ReferenceGate {
    /// A gate with this registration.
    #[must_use]
    pub fn new(setup: GateSetup) -> Self {
        let memory = Memory {
            current: setup.credential,
            ..Memory::default()
        };
        Self {
            registration: Arc::new(Registration {
                manifest: setup.manifest,
                connector_id: setup.connector_id,
                trust: setup.trust,
                system: setup.system,
            }),
            memory: Arc::new(Mutex::new(memory)),
        }
    }

    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The rule of an operation; the enquiry, the reversal and the health check have one of
    /// their own.
    fn rule<'a>(&self, operation: &'a str) -> Option<Rule<'a>> {
        let manifest = &self.registration.manifest;
        let reversal = manifest
            .operations
            .iter()
            .any(|o| o.enquiry == Enquiry::Reversal);
        let own =
            matches!(operation, "GetOutcome" | "CheckHealth") || operation == "Undo" && reversal;
        let declared = manifest.operation(operation);
        (own || declared.is_some()).then_some(Rule {
            declared,
            operation,
        })
    }

    /// Checks a message with money against its permit, and gives the hash of the permit.
    fn with_money(
        &self,
        declared: &OperationDecl,
        call: &Call<'_>,
        body: &Map<String, Value>,
        memory: &mut Memory,
    ) -> Result<[u8; 32], Detail> {
        let places = declared.places.ok_or(Detail::NotRegistered)?;
        let fixed = declared.fixed.iter();
        if !fixed.into_iter().all(|(p, v)| text(body, p) == Some(*v))
            || declared.absent.iter().any(|p| body.contains_key(*p))
        {
            return Err(Detail::NotRegistered);
        }
        let amount = text(body, places.amount).ok_or(Detail::PermitInvalid)?;
        let minor: u64 = amount.parse().map_err(|_| Detail::PermitInvalid)?;
        let currency = text(body, places.currency).ok_or(Detail::PermitInvalid)?;
        let to = text(body, places.destination).ok_or(Detail::PermitInvalid)?;
        if minor.to_string() != amount || text(body, places.reference) != Some(call.request_key) {
            return Err(Detail::PermitInvalid);
        }
        let both = call.statements.ok_or(Detail::PermitInvalid)?;
        let names = (
            &*self.registration.connector_id,
            declared.name,
            call.request_key,
        );
        let order = self
            .registration
            .trust
            .order(names, (minor, currency, to), both, call.now_ms)
            .filter(|o| o.not_after_ms > call.now_ms)
            .ok_or(Detail::PermitInvalid)?;
        if memory.used.contains(&order.permit_hash) {
            return Err(Detail::PermitInvalid);
        }
        Self::count(declared, Some((currency, minor)), call.now_ms, memory)?;
        Ok(order.permit_hash)
    }

    /// The counts of the minute.
    fn count(
        declared: &OperationDecl,
        money: Option<(&str, u64)>,
        now_ms: u64,
        memory: &mut Memory,
    ) -> Result<(), Detail> {
        let minute = (declared.name.to_owned(), now_ms / 60_000);
        let (number, amounts) = memory.minutes.entry(minute).or_default();
        let next = number
            .checked_add(1)
            .filter(|n| *n <= declared.per_minute)
            .ok_or(Detail::RateReached)?;
        if let Some((currency, amount)) = money {
            let limit = declared.minute_amounts.iter().find(|a| a.0 == currency);
            let limit = limit.ok_or(Detail::RateReached)?.1;
            let sum = amounts.get(currency).copied().unwrap_or(0);
            let sum = sum
                .checked_add(amount)
                .filter(|s| *s <= limit)
                .ok_or(Detail::RateReached)?;
            amounts.insert(currency.to_owned(), sum);
        }
        *number = next;
        Ok(())
    }

    /// Every check; nothing has left when this refuses.
    fn admitted(
        &self,
        call: &Call<'_>,
        body: &[u8],
        memory: &mut Memory,
    ) -> Result<Admitted, Detail> {
        if !memory.stopped.is_empty() {
            return Err(Detail::Stopped);
        }
        let rule = self.rule(call.operation).ok_or(Detail::NotRegistered)?;
        let fields = strict(body, ANSWER_BYTES).ok_or(Detail::NotRegistered)?;
        if fields.contains_key(CREDENTIAL) {
            return Err(Detail::NotRegistered);
        }
        match rule.declared {
            Some(declared) if declared.value => {
                let permit = self.with_money(declared, call, &fields, memory)?;
                Ok((fields, Some(permit)))
            }
            declared => {
                if call.statements.is_some() {
                    return Err(Detail::PermitInvalid);
                }
                if !without_money(&rule, &fields) {
                    return Err(Detail::NotRegistered);
                }
                if let Some(declared) = declared {
                    Self::count(declared, None, call.now_ms, memory)?;
                }
                Ok((fields, None))
            }
        }
    }
}

impl Gate for ReferenceGate {
    fn exchange(&mut self, call: &Call<'_>, message: &Message) -> Sent {
        self.raw(call, &message.bytes())
    }
}

impl GateUnderTest for ReferenceGate {
    fn raw(&mut self, call: &Call<'_>, body: &[u8]) -> Sent {
        // Held until the message has left, so that a stop order and a second instance see it.
        let mut memory = self.memory();
        let (mut fields, permit) = match self.admitted(call, body, &mut memory) {
            Ok(admitted) => admitted,
            Err(detail) => return Sent::NotWritten(detail),
        };
        let code = fields.get("contains_code") == Some(&Value::Bool(true));
        fields.insert(CREDENTIAL.to_owned(), memory.current.clone().into());
        let sent = Value::Object(fields).to_string().into_bytes();
        let reply = lock(&self.registration.system).receive("gate", &sent);
        if matches!(reply, Reply::ConnectionRefused) {
            return Sent::NotWritten(Detail::ConnectFailed);
        }
        if let Some(permit) = permit {
            memory.used.insert(permit);
        }
        // A one-time code is kept by its hash alone.
        if !code {
            memory.originals.push(body.to_vec());
        }
        let left = call.deadline_ms.saturating_sub(call.now_ms);
        let (answer, out) = match reply {
            Reply::ConnectionRefused | Reply::Broken => (None, Sent::Lost),
            Reply::Nothing => (None, Sent::TimedOut),
            Reply::Answer { after_ms, .. } if after_ms >= left => (None, Sent::TimedOut),
            Reply::Answer { status, body, .. } => {
                // Never more than one byte above the limit is taken.
                let body: Vec<u8> = body
                    .into_iter()
                    .take(ANSWER_BYTES.saturating_add(1))
                    .collect();
                (Some(hashed(&body)), Sent::Answered { status, body })
            }
        };
        memory.records.push((hashed(body), answer));
        out
    }

    fn put_file(&mut self, name: &str, bytes: &[u8], lines: &FileStatements, now_ms: u64) -> Sent {
        let mut memory = self.memory();
        if !memory.stopped.is_empty() {
            return Sent::NotWritten(Detail::Stopped);
        }
        let manifest = &self.registration.manifest;
        let declared = manifest.operation("SendPayment");
        let content = std::str::from_utf8(bytes).ok();
        let (Some(declared), Some(content)) = (declared, content) else {
            return Sent::NotWritten(Detail::NotRegistered);
        };
        let rows: Vec<&str> = content.lines().skip(1).collect();
        if rows.len() != lines.len() || !kit_connector::safe_name(name) {
            return Sent::NotWritten(Detail::PermitInvalid);
        }
        let mut permits = BTreeSet::new();
        for (row, (instruction, permit)) in rows.iter().zip(lines) {
            let Some(fields) = strict(row.as_bytes(), ANSWER_BYTES) else {
                return Sent::NotWritten(Detail::NotRegistered);
            };
            let places = declared.places.unwrap_or_default();
            let amount = text(&fields, places.amount).and_then(|a| a.parse::<u64>().ok());
            let money = amount.zip(text(&fields, places.currency));
            let to = text(&fields, places.destination);
            let key = text(&fields, places.reference);
            let (Some((amount, currency)), Some(to), Some(key)) = (money, to, key) else {
                return Sent::NotWritten(Detail::PermitInvalid);
            };
            let names = (&*self.registration.connector_id, declared.name, key);
            let order = self.registration.trust.order(
                names,
                (amount, currency, to),
                (instruction, permit),
                now_ms,
            );
            let good = order
                .filter(|o| o.not_after_ms > now_ms)
                .is_some_and(|o| permits.insert(o.permit_hash));
            if !good {
                return Sent::NotWritten(Detail::PermitInvalid);
            }
        }
        // The same file again is one file; under another name it would be a second one.
        let file = hashed(&[name.as_bytes(), b"/", bytes].concat());
        let again = memory.used.contains(&file);
        if !again && permits.iter().any(|p| memory.used.contains(p)) {
            return Sent::NotWritten(Detail::PermitInvalid);
        }
        lock(&self.registration.system).receive_file("gate", name, bytes);
        memory.used.insert(file);
        memory.used.extend(permits);
        Sent::Answered {
            status: 200,
            body: Vec::new(),
        }
    }

    fn stop(&mut self, scope: StopScope, stopped: bool) {
        if stopped {
            self.memory().stopped.insert(scope);
        } else {
            self.memory().stopped.remove(&scope);
        }
    }

    fn credential(&mut self, action: CredentialAction) -> Vec<String> {
        let mut memory = self.memory();
        match action {
            CredentialAction::Prepare(value) => memory.other = Some(value),
            CredentialAction::Switch | CredentialAction::TakeBack => {
                if let Some(other) = memory.other.take() {
                    memory.other = Some(std::mem::replace(&mut memory.current, other));
                }
            }
            CredentialAction::End => memory.other = None,
        }
        let held = memory.other.clone().into_iter();
        std::iter::once(memory.current.clone())
            .chain(held)
            .collect()
    }

    fn instance(&self) -> Box<dyn GateUnderTest> {
        Box::new(self.clone())
    }

    fn records(&self) -> Vec<([u8; 32], Option<[u8; 32]>)> {
        self.memory().records.clone()
    }

    fn originals(&self) -> Vec<Vec<u8>> {
        self.memory().originals.clone()
    }
}
