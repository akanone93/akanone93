// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The state of a session, and every page of §15 with a network that loses, delays and repeats.

use crate::gateway::Gateway;
use crate::platform::{Closed, RESUME, Store};
use crate::tree::{Entry, pages};
use crate::words::english;

const NUMBER: &str = "+251911000001";

fn holds(all: &[u8], text: &str) -> bool {
    all.windows(text.len()).any(|at| at == text.as_bytes())
}

// Verifies: PLT-086.
// Example: PLT-086/a.
#[test]
fn a_session_leaves_nothing_and_holds_nothing_in_clear() {
    let mut store = Store::new();
    store.open(NUMBER, "s1");
    store.input(NUMBER, "s1", 0, "+251911223344").unwrap();
    store.input(NUMBER, "s1", 1, "500.00").unwrap();
    for text in [NUMBER, "+251911223344", "500.00"] {
        assert!(!holds(&store.raw(), text), "{text}");
    }
    store.end(NUMBER);
    assert_eq!(store.raw(), Vec::<u8>::new());
    assert_eq!(store.input(NUMBER, "s1", 2, "1"), Err(Closed::NoSession));
}

// Verifies: PLT-086.
#[test]
fn an_interrupted_session_is_deleted_after_the_time_to_resume() {
    let mut store = Store::new();
    store.open(NUMBER, "s1");
    store.interrupt(NUMBER);
    store.now = RESUME;
    assert!(store.load(NUMBER).is_some());
    // The interrupted session takes no input.
    assert_eq!(store.input(NUMBER, "s1", 0, "1"), Err(Closed::NoSession));
    store.now = RESUME + 1;
    assert!(store.load(NUMBER).is_none() && store.raw().is_empty());
}

// Verifies: PLT-086. The end that `identity` sets closes the session of that person only.
#[test]
fn a_session_that_identity_ends_is_closed() {
    let mut store = Store::new();
    store.open(NUMBER, "s1");
    store.open("+251911000002", "s2");
    store.ended_by_identity("s1");
    assert_eq!(store.input(NUMBER, "s1", 0, "1"), Err(Closed::NoSession));
    assert_eq!(store.input("+251911000002", "s2", 0, "1"), Ok(1));
}

#[derive(Debug, Clone, Copy)]
enum Network {
    Arrives,
    Twice,
    Lost,
    AfterTheEnd,
}

fn run(page: &Entry, network: Network) {
    assert!(!page.input.is_empty() && page.operations.len() <= 3);
    let mut store = Store::new();
    let mut gateway = Gateway::new(english());
    gateway.dialled("s1", NUMBER);
    store.open(NUMBER, "s1");
    if page.secret {
        // Without its content such a page never reaches the phone.
        assert!(gateway.ordinary("s1", &page.text).is_err(), "{}", page.path);
        return;
    }
    let shown = gateway.ordinary("s1", &page.text).is_ok();
    // §15 names "Change PIN" in a menu, and a page without a content that holds a word for a
    // PIN is not sent (proofs.md §2.5): the words of that menu must be others.
    assert_eq!(shown, page.path != "1.98.5", "{}", page.path);
    let step = match network {
        Network::Lost => 0,
        Network::Arrives => store.input(NUMBER, "s1", 0, "1").unwrap(),
        Network::Twice => {
            let first = store.input(NUMBER, "s1", 0, "1").unwrap();
            assert_eq!(
                store.input(NUMBER, "s1", 0, "1"),
                Ok(first),
                "the same page"
            );
            first
        }
        Network::AfterTheEnd => {
            store.end(NUMBER);
            assert_eq!(store.input(NUMBER, "s1", 0, "1"), Err(Closed::NoSession));
            return;
        }
    };
    let state = store.load(NUMBER).unwrap();
    assert_eq!((state.step, state.typed.len()), (step, step as usize));
}

// Verifies: RCH-066.
#[test]
fn every_page_of_the_document_runs_with_loss_delay_and_repeats() {
    let pages = pages();
    assert!(pages.len() > 60, "the tree of §15: {}", pages.len());
    assert!(pages.iter().any(|p| p.secret) && pages.iter().any(|p| p.private));
    for page in &pages {
        for network in [
            Network::Arrives,
            Network::Twice,
            Network::Lost,
            Network::AfterTheEnd,
        ] {
            run(page, network);
        }
    }
}
