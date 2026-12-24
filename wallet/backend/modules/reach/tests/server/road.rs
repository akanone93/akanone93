// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The road of a payment over USSD: phone, gateway, platform and a stand-in for the engine of
//! movements. The stand-in makes one movement for each key and each quote.

use std::collections::BTreeMap;

use kit_db::IdempotencyKey;
use kit_ids::PartyId;
use reach::ussd::{Answered, Interrupted, Resume, Return, Times, answered, resume, step_key};

use crate::gateway::{Gateway, Sealed, SecretStep};
use crate::platform::Store;
use crate::words::{english, payment, step};

pub(crate) const NUMBER: &str = "+251911000001";
pub(crate) const TO: &str = "+251911223344";
/// The number of the page that takes the PIN.
const PIN_STEP: u32 = 9;

pub(crate) fn person(n: u8) -> PartyId {
    format!("pty_01jv000000e0080000000000{n:02}")
        .parse()
        .unwrap()
}

/// The other modules, as far as this road needs them.
#[derive(Default)]
pub(crate) struct Cell {
    /// Quote by the key of its step.
    pub(crate) quotes: BTreeMap<String, String>,
    /// Quote and reference of each movement by the key of its call.
    pub(crate) movements: BTreeMap<String, (String, String)>,
    /// What `messages` has sent.
    pub(crate) sms: Vec<String>,
    /// Whether the answer of an approval is lost.
    pub(crate) silent: bool,
}

impl Cell {
    fn prepare(&mut self, key: IdempotencyKey) -> String {
        let next = format!("qte_{}", self.quotes.len().saturating_add(1));
        self.quotes.entry(key.to_string()).or_insert(next).clone()
    }

    /// One movement for each key: a repeat of the call finds the first.
    fn approve(&mut self, key: IdempotencyKey, quote: &str) -> Option<String> {
        let next = format!("MV{}", self.movements.len() + 1);
        let sms = &mut self.sms;
        let (_, reference) = self.movements.entry(key.to_string()).or_insert_with(|| {
            sms.push(format!("Sent. Ref {next}"));
            (quote.to_owned(), next)
        });
        (!self.silent).then(|| reference.clone())
    }

    /// What `movement.Get` answers for a quote.
    pub(crate) fn result_of(&self, quote: &str) -> Option<&str> {
        let found = self.movements.values().find(|(of, _)| of == quote);
        found.map(|(_, reference)| reference.as_str())
    }
}

pub(crate) struct Phone {
    pub(crate) gateway: Gateway,
    pub(crate) store: Store,
    pub(crate) cell: Cell,
    pub(crate) secret: SecretStep,
    quote: String,
}

impl Phone {
    pub(crate) fn new() -> Self {
        let words = english();
        let secret = step(&payment(TO), &words);
        Self {
            gateway: Gateway::new(words),
            store: Store::new(),
            cell: Cell::default(),
            secret,
            quote: String::new(),
        }
    }

    pub(crate) fn dial(&mut self, session: &str) {
        self.gateway.dialled(session, NUMBER);
        self.store.open(NUMBER, session);
    }

    /// One input of the network; the call that it makes carries the key of its step.
    pub(crate) fn input(&mut self, session: &str, at: u32, value: &str) -> u32 {
        let next = self.store.input(NUMBER, session, at, value).unwrap();
        if value.contains('.') && next == at + 1 {
            self.quote = self.cell.prepare(step_key(session, at));
        }
        next
    }

    /// The page with a secret and the PIN. The platform notes what the PIN was given for
    /// before it calls.
    pub(crate) fn confirm(&mut self, session: &str) -> Sealed {
        if self.quote.is_empty() {
            self.quote = self.cell.prepare(step_key(session, 0));
        }
        self.gateway.secret(session, &self.secret).unwrap();
        let sealed = self.gateway.digits(session, b"4821".to_vec()).unwrap();
        self.store.confirmed(NUMBER, &self.quote);
        sealed
    }

    /// The call that carries the envelope, as the platform makes it and repeats it.
    pub(crate) fn approve(&mut self, session: &str) -> Answered<String> {
        let outcome = self.cell.approve(step_key(session, PIN_STEP), &self.quote);
        answered(outcome, 100, &Times::new(120, 3, 300, 180).unwrap())
    }

    pub(crate) fn comes_back(&mut self, who: PartyId, line_changed: bool) -> Resume {
        let Some(state) = self.store.load(NUMBER) else {
            return Resume::Anew;
        };
        let kept = Interrupted {
            person: person(1),
            at_ms: state.interrupted_at.unwrap(),
            typed: state.typed,
            private_from: None,
            confirmed: state.confirmed,
        };
        let back = Return {
            person: who,
            now_ms: self.store.now,
            line_changed,
        };
        resume(kept, &back, &Times::new(120, 3, 300, 180).unwrap())
    }
}
