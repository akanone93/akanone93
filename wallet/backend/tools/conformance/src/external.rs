// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The external system as the suite uses it: the control interface of §9.4 and the record of
//! what arrived. "Nothing arrived" is read from here and never from a program.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};
use wallet_sim::{Arrival, Callback, Match, PaymentView, Reply, Scenario, Simulator};

/// The system of one case, shared by gate and suite.
pub type Shared = Arc<Mutex<dyn ExternalSystem>>;

/// The external system of one case.
pub trait ExternalSystem: Send {
    /// A scenario for what matches.
    fn install(&mut self, matching: Match, scenario: Scenario, times: u32);
    /// The clock moves and what is due comes.
    fn advance(&mut self, by_ms: u64) -> Vec<Callback>;
    /// A callback is stored.
    fn acknowledge(&mut self, id: &str);
    /// A message of this name and content, due now.
    fn send_callback(&mut self, name: &str, content: &Value);
    /// The key of its callbacks.
    fn callback_key(&self) -> Vec<u8>;
    /// The next request gets these bytes.
    fn force(&mut self, status: u16, body: &[u8]);
    /// The next requests are lost.
    fn lose(&mut self, count: u32);
    /// Only these credentials are taken.
    fn demand(&mut self, values: Vec<String>);
    /// `ok`, `limited` or `down`.
    fn set_state(&mut self, state: &str);
    /// One request.
    fn receive(&mut self, sender: &str, bytes: &[u8]) -> Reply;
    /// One file.
    fn receive_file(&mut self, sender: &str, name: &str, bytes: &[u8]);
    /// How many files it holds.
    fn delivered_files(&self) -> usize;
    /// What it holds about a reference.
    fn payment(&self, reference: &str) -> Option<PaymentView>;
    /// Its statement as a file.
    fn statement(&self, number: u64, currency: &str) -> Vec<u8>;
    /// Every request and file that arrived.
    fn arrivals(&self) -> Vec<Arrival>;
    /// How many payments stand.
    fn executed(&self) -> usize;
    /// How many holds stand.
    fn holds(&self) -> usize;
    /// An answer of this system that says `status` about a payment, to be changed by a case.
    fn answer_about(&self, status: &str, payment: (u64, &str, &str), reference: &str) -> Value;
}

const OWN: &str = "case";

/// `wallet-sim` with one own instance.
pub struct SimulatedSystem(Simulator);

/// The guard of a system, also after a case that ended badly.
pub(crate) fn lock(system: &Shared) -> MutexGuard<'_, dyn ExternalSystem + 'static> {
    system.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SimulatedSystem {
    /// A system with its own seed and clock.
    #[must_use]
    pub fn shared(seed: u64, start_ms: u64) -> Shared {
        let mut sim = Simulator::new(start_ms);
        // A new simulator has no instance of this name, so this cannot be refused.
        let _ = sim.create(OWN, seed, start_ms);
        Arc::new(Mutex::new(Self(sim)))
    }
}

// The own instance exists from the start, so no call below can be refused for it.
impl ExternalSystem for SimulatedSystem {
    fn install(&mut self, matching: Match, scenario: Scenario, times: u32) {
        let _ = self.0.install(OWN, matching, scenario, times);
    }
    fn advance(&mut self, by_ms: u64) -> Vec<Callback> {
        self.0.advance(OWN, by_ms).unwrap_or_default()
    }
    fn acknowledge(&mut self, id: &str) {
        let _ = self.0.acknowledge(OWN, id);
    }
    fn send_callback(&mut self, name: &str, content: &Value) {
        let _ = self.0.send_callback(OWN, name, content);
    }
    fn callback_key(&self) -> Vec<u8> {
        self.0.callback_key(OWN).unwrap_or_default()
    }
    fn force(&mut self, status: u16, body: &[u8]) {
        let _ = self.0.force(OWN, status, body);
    }
    fn lose(&mut self, count: u32) {
        let _ = self.0.lose(OWN, count);
    }
    fn demand(&mut self, values: Vec<String>) {
        let _ = self.0.demand(OWN, values);
    }
    fn set_state(&mut self, state: &str) {
        let _ = self.0.set_state(OWN, state);
    }
    fn receive(&mut self, sender: &str, bytes: &[u8]) -> Reply {
        let reply = self.0.receive(OWN, sender, bytes);
        reply.unwrap_or(Reply::ConnectionRefused)
    }
    fn receive_file(&mut self, sender: &str, name: &str, bytes: &[u8]) {
        let _ = self.0.receive_file(OWN, sender, name, bytes);
    }
    fn delivered_files(&self) -> usize {
        self.0.delivered_files(OWN)
    }
    fn payment(&self, reference: &str) -> Option<PaymentView> {
        self.0.payment(OWN, reference)
    }
    fn statement(&self, number: u64, currency: &str) -> Vec<u8> {
        self.0.statement(OWN, number, currency)
    }
    fn arrivals(&self) -> Vec<Arrival> {
        self.0
            .requests(OWN)
            .map_or_else(|_| Vec::new(), <[_]>::to_vec)
    }
    fn executed(&self) -> usize {
        self.0.executed(OWN)
    }
    fn holds(&self) -> usize {
        self.0.holds(OWN)
    }
    fn answer_about(&self, status: &str, payment: (u64, &str, &str), reference: &str) -> Value {
        let (amount, currency, to) = payment;
        json!({"status": status, "id": "SIM-0-1", "amt": amount.to_string(), "ccy": currency,
            "to": to, "ref": reference})
    }
}
