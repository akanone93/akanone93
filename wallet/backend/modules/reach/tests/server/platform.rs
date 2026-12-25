// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A simulator of the sessions of the platform (`PLT-086`, `PLT-090`): the state of a running
//! session, sealed, and nothing after it. The platform is not of this repository; what stands
//! here is what the cell asks of it.

use std::collections::BTreeMap;

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use proofs::Hash;

/// How long an interrupted session is kept, `reach.ussdResume`.
pub(crate) const RESUME: u64 = 300_000;

/// What the platform keeps of a running session. No name, language or balance.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct State {
    pub(crate) session: String,
    /// The number of the page that waits for an input.
    pub(crate) step: u32,
    /// What was typed so far; never a PIN.
    pub(crate) typed: Vec<String>,
    /// What the PIN was given for.
    pub(crate) confirmed: Option<String>,
    pub(crate) interrupted_at: Option<u64>,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Closed {
    NoSession,
    FutureStep,
}

pub(crate) struct Store {
    /// By a hash of the number; the number itself stands nowhere.
    sealed: BTreeMap<[u8; 32], (String, Vec<u8>)>,
    key: [u8; 32],
    pub(crate) now: u64,
}

fn of(number: &str) -> [u8; 32] {
    *Hash::of(number.as_bytes()).as_bytes()
}

impl Store {
    pub(crate) fn new() -> Self {
        Self {
            sealed: BTreeMap::new(),
            key: [9; 32],
            now: 0,
        }
    }

    fn keep(&mut self, number: &str, state: &State) {
        let interrupted = state
            .interrupted_at
            .map_or(String::new(), |at| at.to_string());
        let confirmed = state.confirmed.clone().unwrap_or_default();
        let mut fields = vec![state.step.to_string(), interrupted, confirmed];
        fields.extend(state.typed.iter().cloned());
        let key = RandomizedNonceKey::new(&AES_256_GCM, &self.key).unwrap();
        let mut text = fields.join("\u{1f}").into_bytes();
        let aad = Aad::from(of(number));
        let nonce = key.seal_in_place_append_tag(aad, &mut text).unwrap();
        let mut sealed = nonce.as_ref().to_vec();
        sealed.append(&mut text);
        self.sealed
            .insert(of(number), (state.session.clone(), sealed));
    }

    pub(crate) fn load(&mut self, number: &str) -> Option<State> {
        self.purge();
        let (session, sealed) = self.sealed.get(&of(number))?;
        let (nonce, text) = sealed.split_at_checked(12)?;
        let key = RandomizedNonceKey::new(&AES_256_GCM, &self.key).unwrap();
        let mut text = text.to_vec();
        let nonce = Nonce::try_assume_unique_for_key(nonce).unwrap();
        let aad = Aad::from(of(number));
        let plain = key.open_in_place(nonce, aad, &mut text).unwrap();
        let mut fields = std::str::from_utf8(plain).unwrap().split('\u{1f}');
        Some(State {
            session: session.clone(),
            step: fields.next()?.parse().ok()?,
            interrupted_at: fields.next()?.parse().ok(),
            confirmed: fields.next().filter(|c| !c.is_empty()).map(str::to_owned),
            typed: fields.map(str::to_owned).collect(),
        })
    }

    /// A new session of the number; it takes the place of any other.
    pub(crate) fn open(&mut self, number: &str, session: &str) {
        let state = State {
            session: session.to_owned(),
            step: 0,
            typed: Vec::new(),
            confirmed: None,
            interrupted_at: None,
        };
        self.keep(number, &state);
    }

    /// One input of the network for the page `step`. A page that was answered before comes
    /// again, and nothing is taken twice.
    pub(crate) fn input(
        &mut self,
        number: &str,
        session: &str,
        step: u32,
        value: &str,
    ) -> Result<u32, Closed> {
        let mut state = self.load(number).ok_or(Closed::NoSession)?;
        if state.session != session || state.interrupted_at.is_some() {
            return Err(Closed::NoSession);
        }
        if step > state.step {
            return Err(Closed::FutureStep);
        }
        if step == state.step {
            state.step += 1;
            state.typed.push(value.to_owned());
            self.keep(number, &state);
        }
        Ok(state.step)
    }

    pub(crate) fn confirmed(&mut self, number: &str, of: &str) {
        if let Some(mut state) = self.load(number) {
            state.confirmed = Some(of.to_owned());
            self.keep(number, &state);
        }
    }

    /// How many sessions are held.
    pub(crate) fn places(&self) -> usize {
        self.sealed.len()
    }

    pub(crate) fn interrupt(&mut self, number: &str) {
        if let Some(mut state) = self.load(number) {
            state.interrupted_at = Some(self.now);
            self.keep(number, &state);
        }
    }

    pub(crate) fn end(&mut self, number: &str) {
        self.sealed.remove(&of(number));
    }

    /// `identity` has ended the session of a person.
    pub(crate) fn ended_by_identity(&mut self, session: &str) {
        self.sealed
            .retain(|_, (of_session, _)| of_session != session);
    }

    fn purge(&mut self) {
        let now = self.now;
        let key = RandomizedNonceKey::new(&AES_256_GCM, &self.key).unwrap();
        self.sealed.retain(|number, (_, sealed)| {
            let Some((nonce, text)) = sealed.split_at_checked(12) else {
                return false;
            };
            let mut text = text.to_vec();
            let nonce = Nonce::try_assume_unique_for_key(nonce).unwrap();
            let plain = key.open_in_place(nonce, Aad::from(*number), &mut text);
            let at = plain.ok().and_then(|plain| {
                let text = std::str::from_utf8(plain).ok()?;
                text.split('\u{1f}').nth(1)?.parse::<u64>().ok()
            });
            at.is_none_or(|at| now.saturating_sub(at) <= RESUME)
        });
    }

    /// Everything that is stored, as it is stored.
    pub(crate) fn raw(&self) -> Vec<u8> {
        let parts = self.sealed.iter().flat_map(|(number, (session, sealed))| {
            [
                number.to_vec(),
                session.clone().into_bytes(),
                sealed.clone(),
            ]
        });
        parts.flatten().collect()
    }
}
