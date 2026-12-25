// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One case: its own program, gate and external system, a clock and a stream of values that
//! come from the seed, so that no run uses the keys, times or accounts of another.

use kit_connector::{
    CallbackSecret, Earlier, Enquiry, Envelope, Manifest, OperationDecl, Outcome, RawCallback,
};
use proofs::Hash;
use serde_json::{Map, Value};
use wallet_sim::{Callback, Match, Scenario};

use crate::external::{Shared, lock};
use crate::gate::{GateSetup, GateUnderTest};
use crate::keys::{CELL, Keyring, Order};
use crate::subject::{Bench, Request, Setup, Subject};

/// The connector of every case.
pub(crate) const CONNECTOR: &str = "conn-a";
/// The configuration version of every case.
pub(crate) const CONFIG: &str = "v1";
/// The time one attempt is given.
const DEADLINE_MS: u64 = 20_000;
/// The currency of a case that does not choose one.
pub(crate) const CURRENCY: &str = "XAF";

pub(crate) struct Rig<'a> {
    pub(crate) bench: &'a dyn Bench,
    pub(crate) document: &'a Map<String, Value>,
    pub(crate) system: Shared,
    pub(crate) gate: Box<dyn GateUnderTest>,
    pub(crate) subject: Box<dyn Subject>,
    pub(crate) manifest: Manifest,
    pub(crate) keyring: Keyring,
    pub(crate) now: u64,
    pub(crate) credential: String,
    /// Every text a program has given back, for the search for secrets and names.
    pub(crate) said: Vec<String>,
    seed: u64,
    drawn: u64,
}

impl<'a> Rig<'a> {
    pub(crate) fn new(
        bench: &'a dyn Bench,
        document: &'a Map<String, Value>,
        seed: u64,
        start_ms: u64,
    ) -> Option<Self> {
        let keyring = Keyring::new(seed);
        let system = bench.system(seed, start_ms);
        let credential = format!("cred-{}", Hash::of(&seed.to_be_bytes()).as_bytes()[0]);
        let credential = format!("{credential}-{seed:016x}");
        lock(&system).demand(vec![credential.clone()]);
        let subject = Self::start(bench, &keyring, &system)?;
        let manifest = subject.describe().clone();
        let gate = bench.gate(GateSetup {
            manifest: manifest.clone(),
            connector_id: CONNECTOR.to_owned(),
            trust: keyring.trust()?,
            system: system.clone(),
            credential: credential.clone(),
        });
        let mut rig = Self {
            bench,
            document,
            system,
            gate,
            subject,
            manifest,
            keyring,
            now: start_ms,
            credential,
            said: Vec::new(),
            seed,
            drawn: 0,
        };
        rig.subject.configure(CONFIG, document);
        Some(rig)
    }

    fn start(bench: &dyn Bench, keyring: &Keyring, system: &Shared) -> Option<Box<dyn Subject>> {
        Some(bench.program(Setup {
            connector_id: CONNECTOR.to_owned(),
            trust: keyring.trust()?,
            signing: keyring.signing(),
            callbacks: CallbackSecret(lock(system).callback_key()),
        }))
    }

    /// A second instance of the program beside the first.
    pub(crate) fn second_program(&self) -> Result<Box<dyn Subject>, &'static str> {
        let mut second =
            Self::start(self.bench, &self.keyring, &self.system).ok_or("bench_cannot_start")?;
        second.configure(CONFIG, self.document);
        Ok(second)
    }

    /// The program ends and starts again; it keeps nothing.
    pub(crate) fn restart(&mut self) -> Result<(), &'static str> {
        self.subject =
            Self::start(self.bench, &self.keyring, &self.system).ok_or("bench_cannot_start")?;
        self.subject.configure(CONFIG, self.document);
        Ok(())
    }

    /// The next value of the stream of this case.
    pub(crate) fn draw(&mut self) -> u64 {
        self.drawn = self.drawn.wrapping_add(1);
        let text = format!("{}.{}", self.seed, self.drawn);
        let hash = Hash::of(text.as_bytes());
        let mut bytes = [0; 8];
        for (to, from) in bytes.iter_mut().zip(hash.as_bytes()) {
            *to = *from;
        }
        u64::from_be_bytes(bytes)
    }

    /// A new request key.
    pub(crate) fn key(&mut self) -> String {
        let (a, b) = (self.draw(), self.draw());
        format!(
            "{:08x}-{:04x}-4{:03x}-9{:03x}-{:012x}",
            a >> 32,
            (a >> 16) & 0xffff,
            a & 0xfff,
            (b >> 48) & 0xfff,
            b & 0xffff_ffff_ffff
        )
    }

    pub(crate) fn declared(&self, operation: &str) -> Result<OperationDecl, &'static str> {
        let declared = self.manifest.operation(operation);
        declared.copied().ok_or("operation_missing")
    }

    /// A request that the external system of the case accepts. The last digits of the
    /// account never choose a scenario.
    pub(crate) fn request(&mut self, operation: &'static str) -> Request {
        // Nothing about a value shows that it comes from a test; the last four digits stay
        // below 9000, so that they choose no scenario.
        let (number, tail) = (self.draw() % 1_000_000, self.draw() % 9_000);
        let holder = ["Abel Tesfaye", "Marta Alemu", "Jonas Bekele", "Sara Haile"];
        let holder = usize::try_from(self.draw() % 4)
            .ok()
            .and_then(|i| holder.get(i))
            .unwrap_or(&"Abel Tesfaye");
        let value = self.manifest.operation(operation).is_some_and(|d| d.value);
        let money = value.then(|| {
            (
                (self.draw() % 8_000).saturating_add(1_000),
                CURRENCY.to_owned(),
            )
        });
        Request {
            operation,
            money,
            account: format!("phone:+2510{number:06}{tail:04}"),
            name: (*holder).to_owned(),
            fields: Map::new(),
        }
    }

    pub(crate) fn envelope(&self, key: &str) -> Envelope {
        Envelope {
            cell: CELL.to_owned(),
            env: proofs::Env::Test,
            connector_id: CONNECTOR.to_owned(),
            config_version: CONFIG.to_owned(),
            request_key: key.to_owned(),
            request_number: 1,
            deadline_ms: self.now.saturating_add(DEADLINE_MS),
        }
    }

    pub(crate) fn order_of(&self, request: &Request, key: &str) -> Order {
        let money = request.money.clone().unwrap_or((1, CURRENCY.to_owned()));
        Order {
            cell: CELL,
            connector: CONNECTOR.to_owned(),
            operation: request.operation.to_owned(),
            key: key.to_owned(),
            amount: money.0,
            currency: money.1,
            to: request.account.clone(),
            not_after_ms: self.now.saturating_add(60_000),
            issued_ms: self.now.saturating_sub(1_000),
        }
    }

    pub(crate) fn statements(
        &mut self,
        request: &Request,
        key: &str,
    ) -> Result<Option<(String, String)>, &'static str> {
        if !self.declared(request.operation)?.value {
            return Ok(None);
        }
        let order = self.order_of(request, key);
        self.keyring.order(&order).map(Some).ok_or("cannot_order")
    }

    pub(crate) fn heard(&mut self, outcome: &Outcome<Value>) {
        let parts = [
            outcome.record.as_ref().map(|r| r.masked.clone()),
            outcome.external_code.clone(),
            outcome.external_ref.clone(),
            outcome.content.as_ref().map(Value::to_string),
            outcome.statement.clone(),
        ];
        self.said.extend(parts.into_iter().flatten());
    }

    /// One attempt with these statements.
    pub(crate) fn attempt(
        &mut self,
        envelope: &Envelope,
        request: &Request,
        statements: Option<&(String, String)>,
    ) -> Outcome<Value> {
        let both = statements.map(|s| (s.0.as_str(), s.1.as_str()));
        let gate: &mut dyn GateUnderTest = &mut *self.gate;
        let outcome = self
            .subject
            .execute(envelope, request, both, self.now, &mut Way(gate));
        self.heard(&outcome);
        outcome
    }

    /// A new request with its own instruction and permit.
    pub(crate) fn send(
        &mut self,
        request: &Request,
        key: &str,
    ) -> Result<Outcome<Value>, &'static str> {
        let statements = self.statements(request, key)?;
        let envelope = self.envelope(key);
        Ok(self.attempt(&envelope, request, statements.as_ref()))
    }

    /// The enquiry about a request that was sent at `sent_ms`.
    pub(crate) fn ask(&mut self, request: &Request, key: &str, sent_ms: u64) -> Outcome<Value> {
        let value = self
            .manifest
            .operation(request.operation)
            .is_some_and(|d| d.value);
        let earlier = Earlier {
            first_sent_ms: sent_ms,
            last_sent_ms: sent_ms,
            not_after_ms: value.then(|| sent_ms.saturating_add(60_000)),
            was_accepted: false,
        };
        let envelope = self.envelope(key);
        let gate: &mut dyn GateUnderTest = &mut *self.gate;
        let outcome = self
            .subject
            .enquire(&envelope, request, earlier, self.now, &mut Way(gate));
        self.heard(&outcome);
        outcome
    }

    /// The clock of the cell and of the external system moves.
    pub(crate) fn wait(&mut self, ms: u64) -> Vec<Callback> {
        self.now = self.now.saturating_add(ms);
        lock(&self.system).advance(ms)
    }

    pub(crate) fn install(&mut self, key: &str, scenario: Scenario) {
        let matching = Match {
            request_key: Some(key.to_owned()),
            ..Match::default()
        };
        lock(&self.system).install(matching, scenario, 1);
    }

    /// Everything that arrived at the external system.
    pub(crate) fn arrived(&self) -> usize {
        lock(&self.system).arrivals().len()
    }

    pub(crate) fn executed(&self) -> usize {
        lock(&self.system).executed()
    }

    /// The names of the operations with and without money.
    pub(crate) fn operations(&self, value: bool) -> Vec<&'static str> {
        let all = self.manifest.operations.iter();
        all.filter(|o| o.value == value).map(|o| o.name).collect()
    }

    /// The first operation with money.
    pub(crate) fn paying(&self) -> Option<&'static str> {
        self.operations(true).first().copied()
    }

    /// An operation for cases that need any request: one with money if there is one.
    pub(crate) fn any(&self) -> Result<&'static str, &'static str> {
        let first = self.manifest.operations.iter().find(|o| o.effect);
        let found = self.paying().or_else(|| first.map(|o| o.name));
        found.ok_or("operation_missing")
    }

    /// An operation with an effect that can be asked about, with money if there is one.
    pub(crate) fn enquirable(&self) -> Option<&'static str> {
        let fits = |o: &&OperationDecl| o.effect && o.enquiry == Enquiry::Supported;
        let mut all = self.manifest.operations.iter().filter(fits);
        let paid = all.clone().find(|o| o.value);
        paid.or_else(|| all.next()).map(|o| o.name)
    }

    /// Moves on far enough that one more request fits into the minute.
    pub(crate) fn next_minute(&mut self) {
        self.wait(60_000_u64.saturating_sub(self.now % 60_000));
    }

    /// The hash of the last answer that the gate passed on.
    pub(crate) fn answered(&self) -> Option<[u8; 32]> {
        self.gate.records().last().and_then(|r| r.1)
    }

    pub(crate) fn raw(callback: &Callback, at_ms: u64) -> RawCallback {
        RawCallback {
            body: callback.body.clone().into_bytes(),
            headers: callback.headers.clone(),
            received_at_ms: at_ms,
        }
    }
}

/// The gate as the way out of a program.
struct Way<'a>(&'a mut dyn GateUnderTest);

impl kit_connector::Gate for Way<'_> {
    fn exchange(
        &mut self,
        call: &kit_connector::Call<'_>,
        message: &kit_connector::Message,
    ) -> kit_connector::Sent {
        self.0.exchange(call, message)
    }
}
