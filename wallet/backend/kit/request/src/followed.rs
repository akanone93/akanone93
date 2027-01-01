// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What has ended, in the memory of a program that holds no database: the programs of the edge
//! follow the signed lists of one owner as every part does (`IDN-054`). The rules are those of
//! `kit_take_list`: the next number only, a start from a list that is so old that nothing before
//! it can matter, and no answer once the last list is older than 5 s.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError, RwLock};

use kit_ids::{Clock, Instant, SessionId};
use proofs::Keys;

use crate::lists::{ListFault, ListItem, ListKeys, ListOwner, check_list};
use crate::pass::{Registers, SessionState, Setup};
use crate::tokens::{TokenKey, read_keys};

/// How long an end can matter, in milliseconds: no token lives longer.
const PAST: i64 = 10 * 60 * 1_000;
/// How old the last list may be, in milliseconds.
const FRESH: i64 = 5_000;
/// How far ahead the clock of the owner may be, in milliseconds.
const AHEAD: i64 = 1_000;

#[derive(Default)]
struct State {
    number: i64,
    at: i64,
    sessions: BTreeMap<SessionId, i64>,
    prints: BTreeMap<[u8; 32], i64>,
    tokens: BTreeMap<String, TokenKey>,
    keys: Option<Arc<Keys>>,
}

/// The copy of the lists of one owner.
pub struct Followed {
    setup: Setup,
    owner: ListOwner,
    keys: ListKeys,
    clock: Arc<dyn Clock>,
    state: RwLock<State>,
}

impl Followed {
    /// An empty copy, which knows nothing and refuses. `installed` are the keys of tokens that
    /// came with the installation, by their names; a list can end them and tell new ones.
    /// Nothing for a key that cannot be read.
    #[must_use]
    pub fn new(
        setup: Setup,
        owner: ListOwner,
        keys: ListKeys,
        installed: Vec<(String, Vec<u8>)>,
        clock: Arc<dyn Clock>,
    ) -> Option<Self> {
        let tokens = installed.into_iter().map(|(name, public)| {
            let key = (owner.name().to_owned(), name.clone(), Some(public), false);
            (name, key)
        });
        let mut state = State {
            tokens: tokens.collect(),
            ..State::default()
        };
        state.keys = Some(Arc::new(told(&setup, &state.tokens)?));
        Some(Self {
            setup,
            owner,
            keys,
            clock,
            state: RwLock::new(state),
        })
    }

    /// The number of the next list; 1 before the first.
    #[must_use]
    pub fn next(&self) -> i64 {
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
        state.number.saturating_add(1)
    }

    /// Takes one list. What it refuses changes nothing.
    ///
    /// # Errors
    /// The first check that was not passed.
    pub fn take(&self, list: &[u8]) -> Result<(), ListFault> {
        let list = check_list(list, self.owner, self.setup.home, &self.keys)?;
        let now = self.clock.now().unix_millis();
        let (number, at) = (list.number(), list.at().unix_millis());
        let past = now.saturating_sub(PAST);
        let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
        let follows = number == state.number.saturating_add(1);
        let goes_on = number > state.number && at < past;
        if at > now.saturating_add(AHEAD) || at < state.at || !(follows || goes_on) {
            return Err(ListFault::Number);
        }
        let mut tokens = state.tokens.clone();
        for item in list.items() {
            match item {
                ListItem::Token(name, public) => {
                    let key = (self.owner.name().to_owned(), name.clone());
                    let key = (key.0, key.1, Some(public.clone()), false);
                    // A name that has ended never comes back, and a key keeps its name.
                    tokens.entry(name.clone()).or_insert(key);
                }
                ListItem::TokenEnd(name) => {
                    let ended = (self.owner.name().to_owned(), name.clone(), None, true);
                    tokens.insert(name.clone(), ended);
                }
                ListItem::Session(_)
                | ListItem::Thumbprint(_)
                | ListItem::Person(_)
                | ListItem::PersonBack(_) => {}
            }
        }
        if tokens != state.tokens {
            let keys = told(&self.setup, &tokens).ok_or(ListFault::Form)?;
            state.keys = Some(Arc::new(keys));
            state.tokens = tokens;
        }
        state.sessions.retain(|_, seen| *seen >= past);
        state.prints.retain(|_, seen| *seen >= past);
        for item in list.items() {
            match item {
                ListItem::Session(id) => drop(state.sessions.insert(*id, now)),
                ListItem::Thumbprint(hash) => drop(state.prints.insert(*hash.as_bytes(), now)),
                _ => {}
            }
        }
        (state.number, state.at) = (number, at);
        Ok(())
    }

    /// The keys that check tokens now.
    #[must_use]
    pub fn token_keys(&self) -> Option<Arc<Keys>> {
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
        state.keys.clone()
    }

    /// The names of these keys.
    #[must_use]
    pub fn token_names(&self) -> Vec<String> {
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
        let live = state.tokens.values().filter(|(.., ended)| !ended);
        live.map(|(_, name, ..)| name.clone()).collect()
    }

    /// Whether the copy can tell anything now.
    #[must_use]
    pub fn is_fresh(&self, now: Instant) -> bool {
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
        state.number > 0 && state.at > now.unix_millis().saturating_sub(FRESH)
    }
}

fn told(setup: &Setup, tokens: &BTreeMap<String, TokenKey>) -> Option<Keys> {
    let all: Vec<TokenKey> = tokens.values().cloned().collect();
    read_keys(setup, &all)
}

impl Registers for Followed {
    fn session(&self, id: SessionId) -> SessionState {
        let fresh = self.is_fresh(self.clock.now());
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
        match (state.sessions.contains_key(&id), fresh) {
            (true, _) => SessionState::Ended,
            (false, true) => SessionState::Live,
            (false, false) => SessionState::Unknown,
        }
    }

    fn key_ended(&self, thumbprint: &proofs::Hash) -> bool {
        let fresh = self.is_fresh(self.clock.now());
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
        !fresh || state.prints.contains_key(thumbprint.as_bytes())
    }

    // No program that follows lists so holds the key of the platform: USSD is refused.
    fn platform_covers(&self, _: &str, _: &str, _: &[u8]) -> bool {
        false
    }
}
