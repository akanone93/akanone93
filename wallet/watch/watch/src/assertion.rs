// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The answer of a security key (WebAuthn): for this site, this origin and this challenge, with
//! the person present and checked, and signed by the key of the copy.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use proofs::Hash;
use serde_json::Value;

/// The address of the console.
#[derive(Clone, Copy)]
pub struct Site<'a> {
    /// The web origin.
    pub origin: &'a str,
    /// The ID of the relying party.
    pub id: &'a str,
}

/// What the browser sends back from the security key.
#[derive(Clone, Copy)]
pub struct Assertion<'a> {
    /// The credential ID.
    pub credential: &'a [u8],
    /// `clientDataJSON`.
    pub client_data: &'a [u8],
    /// The data of the authenticator.
    pub authenticator: &'a [u8],
    /// The signature, DER.
    pub signature: &'a [u8],
}

/// Base64url without padding, as the browser writes the challenge.
fn base64url(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0_u8; 4];
        for (to, from) in word.iter_mut().skip(1).zip(chunk) {
            *to = *from;
        }
        let word = u32::from_be_bytes(word);
        for shift in [18_u32, 12, 6, 0]
            .into_iter()
            .take(chunk.len().saturating_add(1))
        {
            let place = (word.checked_shr(shift).unwrap_or(0) & 63)
                .try_into()
                .unwrap_or(0_usize);
            out.extend(ABC.get(place).map(|b| char::from(*b)));
        }
    }
    out
}

/// The challenge that the browser says it answers, if this is a sign-in at this origin.
pub(crate) fn challenged(client_data: &[u8], origin: &str) -> Option<String> {
    let data: Value = serde_json::from_slice(client_data).ok()?;
    let text = |name: &str| data.get(name).and_then(Value::as_str);
    let inside = data
        .get("crossOrigin")
        .is_none_or(|c| c.as_bool() == Some(false));
    if text("type") != Some("webauthn.get") || text("origin") != Some(origin) || !inside {
        return None;
    }
    text("challenge").map(str::to_owned)
}

pub(crate) fn names(challenge: &str, bytes: &[u8]) -> bool {
    challenge == base64url(bytes)
}

/// The counter of the authenticator, if it is of this site, has seen and checked the person and
/// the signature is that of the key.
pub(crate) fn verified(answer: &Assertion<'_>, site: &str, public: &[u8]) -> Option<u32> {
    let (hash, rest) = answer.authenticator.split_first_chunk::<32>()?;
    let (&flags, rest) = rest.split_first()?;
    let (counter, _) = rest.split_first_chunk::<4>()?;
    // Present (0x01) and checked (0x04).
    if hash != Hash::of(site.as_bytes()).as_bytes() || flags & 0x05 != 0x05 {
        return None;
    }
    let data = Hash::of(answer.client_data);
    let signed = [answer.authenticator, data.as_bytes().as_slice()].concat();
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, public)
        .verify(&signed, answer.signature)
        .ok()?;
    Some(u32::from_be_bytes(*counter))
}
