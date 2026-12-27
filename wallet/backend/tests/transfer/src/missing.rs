// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a real module does not offer yet; the test world answers in its place, here only.
//!
//! `movement.Quote` makes a new quote for every call, also for the same key. The port of
//! `transfers` needs the same quote, so the answers are kept here.

use std::sync::{Mutex, PoisonError};

use transfers::{QuoteAsk, Quoted};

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
