// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `api` reads of a pass before and beside its check: operation, nonce, time, content hash
//! and whether it has a session token. A pass before sign-in has none.

use std::time::Duration;

use kit_ids::Instant;
use kit_request::LONGEST_AGE;
use proofs::{Object, Value, Word as _};

use crate::b64;

const LONGEST: usize = 8192;

pub(crate) struct Peek {
    pub(crate) operation: String,
    pub(crate) content: proofs::Hash,
    pub(crate) nonce: [u8; 16],
    pub(crate) token: bool,
    made: i64,
}

impl Peek {
    pub(crate) fn read(pass: &[u8]) -> Option<Self> {
        let mut object = Object::read(pass, LONGEST).ok()?;
        if object.write().as_bytes() != pass {
            return None;
        }
        let token = match object.take("token") {
            None => false,
            Some(Value::Text(_)) => true,
            Some(Value::List(_)) => return None,
        };
        let mut text = |name| match object.take(name) {
            Some(Value::Text(text)) => Some(text),
            _ => None,
        };
        let (operation, content) = (text("op")?, text("bh")?);
        let (iat, nonce) = (text("iat")?, text("nonce")?);
        let _signature = object.take("sig");
        let _shown_key = object.take("key");
        object.finish().ok()?;
        let iat = proofs::Instant::read(&iat).ok()?;
        Some(Self {
            operation,
            content: proofs::Hash::read(&content).ok()?,
            nonce: b64::decode(&nonce)?.try_into().ok()?,
            token,
            made: i64::try_from(iat.as_millis()).ok()?,
        })
    }

    /// Made at most 60 s ago and not ahead of this clock by more than the tolerance.
    pub(crate) fn fresh(&self, now: Instant, tolerance: Duration) -> bool {
        let millis = |span: Duration| i64::try_from(span.as_millis()).unwrap_or(0);
        now.unix_millis().checked_sub(self.made).is_some_and(|age| {
            age <= millis(LONGEST_AGE) && age >= millis(tolerance).saturating_neg()
        })
    }

    /// Until when its nonce has to be remembered: longer than any instance accepts the pass.
    pub(crate) fn until(&self) -> i64 {
        let longest = i64::try_from(LONGEST_AGE.as_millis()).unwrap_or(0);
        self.made.saturating_add(longest).saturating_add(30_000)
    }
}
