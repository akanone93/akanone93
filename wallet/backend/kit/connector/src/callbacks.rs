// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Messages that the external system sends by itself (§8.3). The sender is proven before
//! anything is read; method and algorithm are never taken from the message. Recognising a
//! message seen before is the duty of the part `connector`, which keeps the IDs.

use aws_lc_rs::hmac;
use serde_json::{Map, Value};

use crate::{ANSWER_BYTES, strict};

/// The longest message that is read (`connector.callbackMaxSize`).
const CALLBACK_BYTES: usize = if ANSWER_BYTES < 1 << 20 {
    ANSWER_BYTES
} else {
    1 << 20
};
/// How old or how far ahead the signed time may be, in milliseconds.
const WINDOW_MS: u64 = 300_000;

/// The registered key that serves for nothing else: keyed hash over time, ID and body.
#[derive(Clone)]
pub struct CallbackSecret(pub Vec<u8>);

/// A message as it arrived.
#[derive(Clone)]
pub struct RawCallback {
    /// The exact bytes.
    pub body: Vec<u8>,
    /// The registered headers: `x-time`, `x-message-id`, `x-signature`, `x-algorithm`.
    pub headers: Vec<(String, String)>,
    /// When it arrived, in milliseconds.
    pub received_at_ms: u64,
}

/// One thing that a message reports.
#[derive(Clone, PartialEq, Eq)]
pub struct CallbackSeen {
    /// Name of the callback of the type.
    pub name: String,
    /// The request it belongs to.
    pub request_key: Option<String>,
    /// Reference of the external system.
    pub external_ref: Option<String>,
    /// Its content.
    pub content: Map<String, Value>,
}

/// What `ReadCallback` answers.
#[derive(Clone, PartialEq, Eq)]
pub struct CallbackRead {
    /// Whether the sender is proven. Without that there is no content.
    pub sender_proven: bool,
    /// Why not.
    pub reason: Option<&'static str>,
    /// The signed ID, by which a repeat is recognised.
    pub message_id: Option<String>,
    /// What it reports.
    pub callbacks: Vec<CallbackSeen>,
    /// The names of its fields, without their values.
    pub masked_body: String,
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

fn header<'a>(raw: &'a RawCallback, name: &str) -> Option<&'a str> {
    let mut found = raw.headers.iter().filter(|h| h.0 == name);
    let first = found.next()?;
    found.next().is_none().then_some(first.1.as_str())
}

/// The signed ID of a message of a proven sender.
fn sender(raw: &RawCallback, secret: &CallbackSecret) -> Result<String, &'static str> {
    if raw.body.len() > CALLBACK_BYTES {
        return Err("too_large");
    }
    if header(raw, "x-algorithm").is_some_and(|a| a != "hmac_sha256") {
        return Err("signature");
    }
    let parts = (header(raw, "x-time"), header(raw, "x-message-id"));
    let (Some(time), Some(id)) = parts else {
        return Err("signature");
    };
    let mac = header(raw, "x-signature")
        .and_then(unhex)
        .ok_or("signature")?;
    let mut signed = format!("{time}.{id}.").into_bytes();
    signed.extend_from_slice(&raw.body);
    let key = hmac::Key::new(hmac::HMAC_SHA256, &secret.0);
    hmac::verify(&key, &signed, &mac).map_err(|_| "signature")?;
    let time: u64 = time.parse().map_err(|_| "time")?;
    if time.abs_diff(raw.received_at_ms) > WINDOW_MS {
        return Err("time");
    }
    Ok(id.to_owned())
}

/// Proves the sender and then reads with the pure function of the connector.
#[must_use]
pub fn read_callback(
    raw: &RawCallback,
    secret: &CallbackSecret,
    read: impl FnOnce(&Map<String, Value>) -> Option<Vec<CallbackSeen>>,
) -> CallbackRead {
    proven(raw, secret, |bytes| {
        let body = strict(bytes, CALLBACK_BYTES)?;
        let callbacks = read(&body)?;
        let names: Vec<&str> = body.keys().map(String::as_str).collect();
        Some((callbacks, names.join(",")))
    })
}

/// As [`read_callback`], for a message that is not JSON. The function of the connector checks
/// the limits of §8.4 itself, before it reads. Only the size is recorded, because the kit does
/// not know the names of its fields.
#[must_use]
pub fn read_raw_callback(
    raw: &RawCallback,
    secret: &CallbackSecret,
    read: impl FnOnce(&[u8]) -> Option<Vec<CallbackSeen>>,
) -> CallbackRead {
    proven(raw, secret, |bytes| {
        Some((read(bytes)?, format!("{} bytes", bytes.len())))
    })
}

/// Proves the sender before anything of the content is read.
fn proven(
    raw: &RawCallback,
    secret: &CallbackSecret,
    read: impl FnOnce(&[u8]) -> Option<(Vec<CallbackSeen>, String)>,
) -> CallbackRead {
    let refused = |sender_proven, reason| CallbackRead {
        sender_proven,
        reason: Some(reason),
        message_id: None,
        callbacks: Vec::new(),
        masked_body: String::new(),
    };
    let message_id = match sender(raw, secret) {
        Ok(id) => id,
        Err(reason) => return refused(false, reason),
    };
    let Some((callbacks, masked_body)) = read(&raw.body) else {
        return refused(true, "unread");
    };
    CallbackRead {
        sender_proven: true,
        reason: None,
        message_id: Some(message_id),
        callbacks,
        masked_body,
    }
}
