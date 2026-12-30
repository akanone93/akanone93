// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Callbacks: signed with a keyed hash over time, ID and body, and sent again until the
//! receiver acknowledges them.

use aws_lc_rs::hmac;

/// How long the external system waits before it sends a message again.
#[must_use]
pub const fn redelivery_ms() -> u64 {
    10_000
}

/// A message that the external system sends by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Callback {
    /// When it is due.
    pub due_ms: u64,
    /// Its ID.
    pub id: String,
    /// Its content.
    pub body: String,
    /// `x-time`, `x-message-id` and `x-signature`.
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Default)]
pub(crate) struct Queue {
    waiting: Vec<(u64, String, String)>,
    made: u64,
}

/// The key of an instance, which serves for nothing else.
pub(crate) fn key(seed: u64) -> Vec<u8> {
    let tag = hmac::Key::new(hmac::HMAC_SHA256, b"wallet-sim callbacks");
    hmac::sign(&tag, &seed.to_be_bytes()).as_ref().to_vec()
}

fn hexadecimal(bytes: &[u8]) -> String {
    let digit = |half: u8| char::from_digit(u32::from(half), 16);
    let halves = bytes.iter().flat_map(|b| [b >> 4, b & 15]);
    halves.filter_map(digit).collect()
}

impl Queue {
    pub(crate) fn push(&mut self, due_ms: u64, body: String) {
        self.made = self.made.saturating_add(1);
        let id = format!("MSG-{}", self.made);
        self.waiting.push((due_ms, id, body));
    }

    pub(crate) fn acknowledge(&mut self, id: &str) {
        self.waiting.retain(|w| w.1 != id);
    }

    /// What is due, in order; each stays until it is acknowledged.
    pub(crate) fn due(&mut self, now_ms: u64, seed: u64) -> Vec<Callback> {
        self.waiting.sort_by_key(|w| w.0);
        let key = hmac::Key::new(hmac::HMAC_SHA256, &key(seed));
        let mut out = Vec::new();
        for (due, id, body) in self.waiting.iter_mut().filter(|w| w.0 <= now_ms) {
            let signed = format!("{now_ms}.{id}.{body}");
            let mac = hexadecimal(hmac::sign(&key, signed.as_bytes()).as_ref());
            out.push(Callback {
                due_ms: *due,
                id: id.clone(),
                body: body.clone(),
                headers: vec![
                    ("x-time".to_owned(), now_ms.to_string()),
                    ("x-message-id".to_owned(), id.clone()),
                    ("x-signature".to_owned(), mac),
                ],
            });
            *due = now_ms.saturating_add(redelivery_ms());
        }
        out
    }
}
