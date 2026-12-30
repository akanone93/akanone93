// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The compact form of a signed statement, with ES256 and three header members only.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use serde_json::{Map, Value};

use crate::b64;

/// A statement taken apart and not yet checked.
pub(crate) struct Compact<'a> {
    pub(crate) typ: String,
    pub(crate) kid: String,
    pub(crate) payload: Vec<u8>,
    signed: &'a str,
    signature: Vec<u8>,
}

fn object(part: &str) -> Option<Map<String, Value>> {
    match serde_json::from_slice(&b64::decode(part)?).ok()? {
        Value::Object(members) => Some(members),
        _ => None,
    }
}

fn text(members: &Map<String, Value>, name: &str) -> Option<String> {
    members.get(name)?.as_str().map(str::to_owned)
}

/// Nothing for another size or form, or another algorithm than ES256.
pub(crate) fn read(token: &str, longest: usize) -> Option<Compact<'_>> {
    if token.len() > longest {
        return None;
    }
    let (signed, signature) = token.rsplit_once('.')?;
    let (header, payload) = signed.split_once('.')?;
    let header = object(header)?;
    if header.len() != 3 || text(&header, "alg")? != "ES256" {
        return None;
    }
    Some(Compact {
        typ: text(&header, "typ")?,
        kid: text(&header, "kid")?,
        payload: b64::decode(payload)?,
        signed,
        signature: b64::decode(signature)?,
    })
}

impl Compact<'_> {
    /// Whether the signature is of this key, 65 bytes.
    pub(crate) fn signed_by(&self, public: &[u8]) -> bool {
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, public)
            .verify(self.signed.as_bytes(), &self.signature)
            .is_ok()
    }
}
