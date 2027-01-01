// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The copy of the lists in the memory of a program of the edge.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    reason = "a test fails loudly"
)]

use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use kit_contract::Module;
use kit_ids::{CellId, FixedClock, Instant, SessionId};
use kit_request::{
    EdgePart, Followed, Home, ListFault, ListItem, ListKeys, ListOwner, Part, Registers as _,
    SessionState, Setup, make_list,
};
use proofs::{Env, Hash};

const NOW: i64 = 1_800_000_000_000;
const MINUTE: i64 = 60_000;

fn at(millis: i64) -> Instant {
    Instant::from_unix_millis(millis).unwrap()
}

/// The bytes of an ID that differs by its last one.
fn id(byte: u8) -> [u8; 16] {
    let mut all = [1; 16];
    for (place, value) in [(6, 0x70), (8, 0x80), (15, byte)] {
        *all.get_mut(place).unwrap() = value;
    }
    all
}

fn pair() -> EcdsaKeyPair {
    EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap()
}

fn public(pair: &EcdsaKeyPair) -> Vec<u8> {
    pair.public_key().as_ref().to_vec()
}

struct Stage {
    owner: EcdsaKeyPair,
    clock: Arc<FixedClock>,
    copy: Followed,
    home: Home,
}

impl Stage {
    fn new() -> Self {
        let home = Home {
            cell: CellId::from_bytes(id(7)).unwrap(),
            env: Env::Test,
            part: Part::Edge(EdgePart::Api),
        };
        let setup = Setup {
            home,
            identity_issuer: home.identity(Part::home(Module::Identity).unwrap()),
            staff_issuer: home.identity(Part::home(Module::Staff).unwrap()),
            tolerance: Duration::from_secs(1),
        };
        let (owner, clock) = (pair(), Arc::new(FixedClock::new(at(NOW))));
        let keys = ListKeys {
            identity: Some(public(&owner)),
            staff: None,
        };
        let installed = vec![("first".to_owned(), public(&pair()))];
        let copy = Followed::new(setup, ListOwner::Identity, keys, installed, clock.clone());
        Self {
            owner,
            clock,
            copy: copy.unwrap(),
            home,
        }
    }

    fn list(&self, n: i64, when: i64, items: &[ListItem]) -> Vec<u8> {
        let sign = |bytes: &[u8]| {
            let signature = self.owner.sign(&SystemRandom::new(), bytes).ok()?;
            Some(signature.as_ref().to_vec())
        };
        make_list(ListOwner::Identity, self.home, n, at(when), items, &sign).unwrap()
    }

    fn take(&self, n: i64, when: i64, items: &[ListItem]) -> Result<(), ListFault> {
        self.copy.take(&self.list(n, when, items))
    }
}

fn session(byte: u8) -> SessionId {
    SessionId::from_bytes(id(byte)).unwrap()
}

// Verifies: IDN-054.
#[test]
fn it_refuses_until_it_knows_and_again_when_it_hears_nothing() {
    let stage = Stage::new();
    let print = Hash::of(b"key");
    assert_eq!(stage.copy.session(session(1)), SessionState::Unknown);
    assert!(stage.copy.key_ended(&print));
    // A start needs a list so old that nothing before it can matter.
    assert_eq!(stage.take(41, NOW - MINUTE, &[]), Err(ListFault::Number));
    stage.take(41, NOW - 11 * MINUTE, &[]).unwrap();
    assert_eq!(stage.copy.session(session(1)), SessionState::Unknown);
    let ended = [ListItem::Session(session(1)), ListItem::Thumbprint(print)];
    stage.take(42, NOW - 1_000, &ended).unwrap();
    assert_eq!(stage.copy.next(), 43);
    assert_eq!(stage.copy.session(session(1)), SessionState::Ended);
    assert_eq!(stage.copy.session(session(2)), SessionState::Live);
    assert!(stage.copy.key_ended(&print) && !stage.copy.key_ended(&Hash::of(b"other")));
    // Silence of more than 5 s: nobody can tell, and what has ended stays ended.
    stage.clock.set(at(NOW + 4_001));
    assert_eq!(stage.copy.session(session(2)), SessionState::Unknown);
    assert_eq!(stage.copy.session(session(1)), SessionState::Ended);
    assert!(stage.copy.key_ended(&Hash::of(b"other")));
}

#[test]
fn a_gap_a_repeat_and_a_foreign_signature_change_nothing() {
    let stage = Stage::new();
    stage.take(1, NOW - 3_000, &[]).unwrap();
    let ended = [ListItem::Session(session(1))];
    for (n, when) in [
        (1, NOW - 2_000),
        (3, NOW - 2_000),
        (2, NOW - 4_000),
        (2, NOW + 2_000),
    ] {
        assert_eq!(stage.take(n, when, &ended), Err(ListFault::Number), "{n}");
    }
    let mut changed = stage.list(2, NOW - 1_000, &ended);
    let place = changed.iter().position(|b| *b == b'2').unwrap();
    *changed.get_mut(place).unwrap() = b'3';
    assert!(stage.copy.take(&changed).is_err());
    let other = Stage::new();
    assert_eq!(
        stage.copy.take(&other.list(2, NOW - 1_000, &ended)),
        Err(ListFault::Signature)
    );
    assert_eq!(stage.copy.session(session(1)), SessionState::Live);
    assert_eq!(stage.copy.next(), 2);
}

#[test]
fn a_key_of_tokens_that_has_ended_never_returns() {
    let stage = Stage::new();
    let second = public(&pair());
    let token = |name: &str| ListItem::Token(name.to_owned(), second.clone());
    assert_eq!(stage.copy.token_names(), ["first"]);
    stage.take(1, NOW, &[token("second")]).unwrap();
    assert_eq!(stage.copy.token_names(), ["first", "second"]);
    let ended = [ListItem::TokenEnd("first".to_owned())];
    stage.take(2, NOW, &ended).unwrap();
    stage.take(3, NOW, &[token("first")]).unwrap();
    assert_eq!(stage.copy.token_names(), ["second"]);
    assert!(stage.copy.token_keys().is_some());
}

// Verifies: IDN-054. An end holds over every later list for as long as a token of the session can
// live, and not a moment less.
#[test]
fn what_has_ended_stays_ended_while_a_token_of_it_can_live() {
    let stage = Stage::new();
    let print = Hash::of(b"key");
    let ended = [ListItem::Session(session(1)), ListItem::Thumbprint(print)];
    stage.take(1, NOW, &ended).unwrap();
    for (n, later) in [(2, 1_000), (3, 5 * MINUTE), (4, 10 * MINUTE)] {
        stage.clock.set(at(NOW + later));
        stage.take(n, NOW + later, &[]).unwrap();
        assert_eq!(stage.copy.session(session(1)), SessionState::Ended, "{n}");
        assert!(stage.copy.key_ended(&print), "{n}");
        assert_eq!(stage.copy.session(session(2)), SessionState::Live, "{n}");
    }
    stage.clock.set(at(NOW + 10 * MINUTE + 1));
    stage.take(5, NOW + 10 * MINUTE + 1, &[]).unwrap();
    assert_eq!(stage.copy.session(session(1)), SessionState::Live);
    assert!(!stage.copy.key_ended(&print));
}

// Verifies: IDN-054. The edges of the times: how old a first list must be, how far ahead the
// clock of the owner may be, and when silence begins to count.
#[test]
fn a_list_counts_to_the_edge_of_its_time_and_not_past_it() {
    let stage = Stage::new();
    assert_eq!(
        stage.take(41, NOW - 10 * MINUTE, &[]),
        Err(ListFault::Number)
    );
    stage.take(41, NOW - 10 * MINUTE - 1, &[]).unwrap();
    // The same list once more is no news, as old as it is.
    let again = stage.take(41, NOW - 10 * MINUTE - 1, &[]);
    assert_eq!(again, Err(ListFault::Number));
    assert_eq!(stage.take(42, NOW + 1_001, &[]), Err(ListFault::Number));
    stage.take(42, NOW + 1_000, &[]).unwrap();
    stage.clock.set(at(NOW + 5_999));
    assert_eq!(stage.copy.session(session(1)), SessionState::Live);
    stage.clock.set(at(NOW + 6_000));
    assert_eq!(stage.copy.session(session(1)), SessionState::Unknown);
}
