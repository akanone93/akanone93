// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of one signature with a security key (`WebAuthn` §7.2, only what the contract needs).

use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use proofs::{Hash, StaffContent, Word as _};

use crate::home::Origins;
use crate::request::StaffSignature;

/// The longest accepted answers of authenticator and browser, in bytes.
const MAX_BYTES: usize = 2048;

/// Where a person of the staff has signed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    /// In the operations portal.
    Portal,
    /// In the safety console.
    Console,
}

/// Checks origin, challenge, the marks for presence and check of the person, and the signature of
/// this key. It says where the person has signed.
pub(crate) fn signed_at(
    signature: &StaffSignature,
    content: &StaffContent,
    public: &[u8],
    origins: &Origins,
) -> Option<Place> {
    let (authenticator, client) = (&signature.authenticator_data, &signature.client_data_json);
    if authenticator.len() > MAX_BYTES || client.len() > MAX_BYTES {
        return None;
    }
    let challenge = content.challenge(&signature.nonce).ok()?.write();
    let begins = |origin: &str| begins_with(client, &challenge, origin);
    let place = if begins(&origins.console) {
        Place::Console
    } else if begins(&origins.portal) {
        Place::Portal
    } else {
        return None;
    };
    let (relying_party, rest) = authenticator.split_at_checked(32)?;
    let marks = *rest.first()?;
    // Bit 0: the person was present. Bit 2: the authenticator has checked the person.
    let fits = relying_party == Hash::of(origins.relying_party.as_bytes()).as_bytes()
        && rest.len() >= 5
        && marks & 5 == 5;
    if !fits {
        return None;
    }
    let signed = [authenticator.as_slice(), Hash::of(client).as_bytes()].concat();
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, public)
        .verify(&signed, &signature.signature)
        .ok()?;
    Some(place)
}

/// Compares the answer of the browser with the one text that it must begin with (the limited
/// check of `WebAuthn` §5.8.1.2), so that no reader of JSON is needed. A page inside a page of
/// another origin is refused.
fn begins_with(client: &[u8], challenge: &str, origin: &str) -> bool {
    let start = format!(
        r#"{{"type":"webauthn.get","challenge":"{challenge}","origin":"{origin}","crossOrigin":false"#
    );
    client
        .strip_prefix(start.as_bytes())
        .is_some_and(|rest| rest == b"}" || (rest.starts_with(b",") && rest.ends_with(b"}")))
}
