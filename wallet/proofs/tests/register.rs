// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the register of used statements is asked, and what its answer is good for.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::collections::BTreeMap;

use proofs::{
    Amount, Hash, Permit, Refusal, RegisterEntry, Session, Statement, StatementName, Unused, Usage,
};
use support::person::session;
use support::{
    CELL, ED25519, ENDS, ISSUER, P256, PERMIT_ID, common, common_of, expected, permit, w,
};

fn waiting(jti: &str, body: &Permit) -> Statement<Unused<Permit>> {
    let cell = w(CELL);
    ED25519
        .make(&common(jti), body)
        .verify(&expected(&cell), &ED25519.keys::<Permit>())
        .unwrap()
}

/// A register as a receiver would have it: the hash of the bytes under issuer and `jti`.
#[derive(Default)]
struct Book(BTreeMap<(String, String), Hash>);

impl Book {
    fn answer(&mut self, entry: RegisterEntry<StatementName>) -> Usage<StatementName> {
        let StatementName { iss, jti } = entry.name();
        let name = (iss.as_str().to_owned(), jti.as_str().to_owned());
        if let Some(before) = self.0.get(&name) {
            entry.found(*before)
        } else {
            self.0.insert(name, entry.hash());
            entry.entered()
        }
    }
}

// Verifies: PRF-001. The same bytes again are no new use but no attack either; the same ID with
// other bytes is a fault of its own, which the receiver reports.
#[test]
fn the_same_bytes_again_differ_from_other_bytes_with_the_same_jti() {
    let mut book = Book::default();
    let mut judge = |jti: &str, body: &Permit| {
        let waiting = waiting(jti, body);
        let usage = book.answer(waiting.entry());
        waiting.use_once(usage).err()
    };
    let other = Permit {
        amount: Amount::new(1).unwrap(),
        ..permit()
    };
    assert_eq!(judge(PERMIT_ID, &permit()), None);
    assert_eq!(judge(PERMIT_ID, &permit()), Some(Refusal::Repeated));
    assert_eq!(judge(PERMIT_ID, &other), Some(Refusal::Conflict));
    let next = "prm_01jv0000000000000000000001";
    assert_eq!(judge(next, &other), None);
}

// Verifies: PRF-001. An answer that was given for one statement does not let another one pass.
#[test]
fn an_answer_counts_for_its_own_statement_only() {
    let other = Permit {
        amount: Amount::new(1).unwrap(),
        ..permit()
    };
    let first = waiting(PERMIT_ID, &permit());
    let own = first.entry().entered();
    assert_eq!(first.use_once(own).err(), None);
    let foreign = [
        waiting("prm_01jv0000000000000000000001", &permit()),
        waiting(PERMIT_ID, &other),
    ];
    for foreign in foreign {
        let usage = foreign.entry().entered();
        let refused = waiting(PERMIT_ID, &permit()).use_once(usage).err();
        assert_eq!(refused, Some(Refusal::Unsure));
    }
}

// Verifies: PRF-001. Two parts may give the same ID to two statements.
#[test]
fn the_name_of_a_statement_is_issuer_and_jti() {
    let nobody = "technical-user-1";
    let cell = w(CELL);
    let keys = {
        let public = support::unhex(P256.public);
        let env = proofs::Env::Live;
        let key = proofs::Key::new::<Permit>(w("k"), P256.alg, w(nobody), w(CELL), env, &public);
        proofs::Keys::new(vec![key.unwrap()]).unwrap()
    };
    let common = proofs::Common {
        iss: w(nobody),
        ..common(PERMIT_ID)
    };
    let draft = proofs::Draft::new(P256.alg, &w("k"), &common, &permit()).unwrap();
    let signature = P256.sign(draft.bytes());
    let expected = proofs::Expected {
        issuer: nobody,
        ..expected(&cell)
    };
    let made = draft.sign(&signature).unwrap();
    let theirs = made.verify::<Permit>(&expected, &keys).unwrap();
    let ours = waiting(PERMIT_ID, &permit());
    assert!(ours.entry().name() != theirs.entry().name());
    let refused = ours.use_once(theirs.entry().entered()).err();
    assert_eq!(refused, Some(Refusal::Unsure));
}

// Verifies: PRF-001. The entry says what the receiver keeps and how long.
#[test]
fn the_entry_holds_name_hash_and_end() {
    let waiting = waiting(PERMIT_ID, &permit());
    let text = ED25519.make(&common(PERMIT_ID), &permit());
    let entry = waiting.entry();
    assert_eq!(entry.name().iss.as_str(), ISSUER);
    assert_eq!(entry.name().jti.as_str(), PERMIT_ID);
    assert_eq!(entry.hash(), Hash::of(text.as_str().as_bytes()));
    assert_eq!(entry.until(), w(ENDS));
}

// Verifies: PRF-001. A token is shown with every request, so nobody asks a register about it.
#[test]
fn a_token_of_a_session_counts_until_it_ends() {
    let cell = w(CELL);
    let common = common_of("token-1", &session());
    let made = ED25519.make(&common, &session());
    let keys = ED25519.keys::<Session>();
    let shown = |now| {
        let expected = proofs::Expected {
            now: w(now),
            ..expected(&cell)
        };
        let checked = made.clone().check_token::<Session>(&expected, &keys);
        checked.err()
    };
    assert_eq!(shown("2026-12-22T09:15:04.120Z"), None);
    assert_eq!(shown("2026-12-22T09:15:04.120Z"), None);
    assert_eq!(shown("2026-12-22T09:20:04.119Z"), None);
    assert_eq!(shown("2026-12-22T09:20:04.120Z"), Some(Refusal::Time));
}
