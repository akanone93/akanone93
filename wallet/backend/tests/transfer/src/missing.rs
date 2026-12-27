// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a real module does not offer yet; the test world answers in its place, here only.
//!
//! `movement.Quote` makes a new quote for every call, also for the same key. The port of
//! `transfers` needs the same quote, so the answers are kept here.

use std::sync::{Mutex, PoisonError};

use transfers::{MandateStanding, QuoteAsk, Quoted, RunAsk};

/// `parties` has no operation that gives the verified numbers of a person: the numbers by which
/// a person was found are remembered, and each is asked about again before it counts.
#[derive(Default)]
pub(crate) struct KeptNumbers(Mutex<Vec<(String, String)>>);

impl KeptNumbers {
    /// Keeps that this number named this person.
    pub(crate) fn found(&self, party: &str, phone: &str) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let pair = (party.to_owned(), phone.to_owned());
        if !kept.contains(&pair) {
            kept.push(pair);
        }
    }

    /// The numbers that have named this person.
    pub(crate) fn of(&self, party: &str) -> Vec<String> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let theirs = kept.iter().filter(|(holder, _)| holder == party);
        theirs.map(|(_, phone)| phone.clone()).collect()
    }
}

/// `movement` has no operation that reads a mandate, and gives a new quote of a run for every
/// call: what it answered is kept here.
#[derive(Default)]
pub(crate) struct KeptMandates {
    standing: Mutex<Vec<(String, MandateStanding)>>,
    runs: Mutex<Vec<([u8; 16], RunAsk, String)>>,
}

impl KeptMandates {
    /// What is known of the mandate; the newest answer counts.
    pub(crate) fn standing(&self, mandate: &str) -> Option<MandateStanding> {
        let kept = self.standing.lock().unwrap_or_else(PoisonError::into_inner);
        let newest = kept.iter().rev().find(|(id, _)| id == mandate);
        newest.map(|(_, standing)| *standing)
    }

    /// Keeps what `movement` answered about the mandate.
    pub(crate) fn learned(&self, mandate: &str, standing: MandateStanding) {
        let mut kept = self.standing.lock().unwrap_or_else(PoisonError::into_inner);
        kept.push((mandate.to_owned(), standing));
    }

    /// The quote of this key for this ask.
    pub(crate) fn run(&self, key: [u8; 16], ask: &RunAsk) -> Option<String> {
        let kept = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
        let same = kept.iter().find(|(k, a, _)| *k == key && a == ask);
        same.map(|(_, _, quote)| quote.clone())
    }

    /// Keeps the quote of this key.
    pub(crate) fn keep_run(&self, key: [u8; 16], ask: RunAsk, quote: String) {
        let mut kept = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
        kept.push((key, ask, quote));
    }
}

/// The quotes that were given, by key.
#[derive(Default)]
pub(crate) struct KeptQuotes(Mutex<Vec<([u8; 16], QuoteAsk, Quoted)>>);

impl KeptQuotes {
    /// The answer of this key for this ask.
    pub(crate) fn find(&self, key: [u8; 16], ask: &QuoteAsk) -> Option<Quoted> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let same = kept.iter().find(|(k, a, _)| *k == key && a == ask);
        same.map(|(_, _, quoted)| again(quoted))
    }

    /// Keeps the answer of this key.
    pub(crate) fn keep(&self, key: [u8; 16], ask: QuoteAsk, quoted: Quoted) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.push((key, ask, quoted));
    }
}

/// The same answer once more.
pub(crate) fn again(quoted: &Quoted) -> Quoted {
    Quoted {
        source: quoted.source.clone(),
        destination: quoted.destination.clone(),
        quote: quoted.quote.clone(),
    }
}
