// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The checks of what a security key and its browser give (`WebAuthn` §7.1 and §7.2, what the
//! contract needs), and base64 as the interface carries bytes.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use kit_contract::Base64;
use proofs::{Hash, PersonKey};

use crate::{Attested, StaffKeyRegistration, StaffSignature, Trust};

const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// The longest accepted answers of authenticator and browser, in bytes.
const MAX_BYTES: usize = 2048;
/// Bit 0: the person was present. Bit 2: the authenticator has checked the person.
const PRESENT_AND_CHECKED: u8 = 0x05;
/// Bit 6: a new credential stands in the data.
const HOLDS_CREDENTIAL: u8 = 0x40;

/// The bytes of a text; nothing for a sign outside the alphabet or bits left over.
pub(crate) fn decode(text: &Base64) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut bits, mut held) = (0_u32, 0_u32);
    for sign in text.as_str().trim_end_matches('=').bytes() {
        let value = SIGNS.iter().position(|s| *s == sign)?;
        bits = (bits << 6) | u32::try_from(value).ok()?;
        held = held.checked_add(6)?;
        if let Some(rest) = held.checked_sub(8) {
            held = rest;
            out.push(u8::try_from((bits >> held) & 0xff).ok()?);
            bits &= (1_u32 << held).wrapping_sub(1);
        }
    }
    (bits == 0 && held < 6).then_some(out)
}

pub(crate) fn encode(bytes: &[u8]) -> Option<Base64> {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0_u8; 4];
        for (to, from) in word.iter_mut().skip(1).zip(chunk) {
            *to = *from;
        }
        let number = u32::from_be_bytes(word);
        for (place, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let sign = usize::try_from((number >> shift) & 63).ok()?;
            out.push(if place <= chunk.len() {
                char::from(*SIGNS.get(sign)?)
            } else {
                '='
            });
        }
    }
    Base64::parse(&out).ok()
}

/// Base64 without padding in the alphabet of addresses, as the browser writes a challenge.
pub(crate) fn url(bytes: &[u8]) -> String {
    let text = encode(bytes).map_or_else(String::new, |text| text.as_str().to_owned());
    text.trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

/// Compares the answer of the browser with the one text that it must begin with (the limited
/// check of `WebAuthn` §5.8.1.2). A page inside a page of another origin is refused.
fn from_origin(client: &[u8], kind: &str, challenge: &str, trust: &Trust) -> bool {
    [&trust.portal, &trust.console]
        .into_iter()
        .any(|origin| starts_at(client, kind, challenge, origin))
}

fn starts_at(client: &[u8], kind: &str, challenge: &str, origin: &str) -> bool {
    let start = format!(
        r#"{{"type":"{kind}","challenge":"{challenge}","origin":"{origin}","crossOrigin":false"#
    );
    client
        .strip_prefix(start.as_bytes())
        .is_some_and(|rest| rest == b"}" || (rest.starts_with(b",") && rest.ends_with(b"}")))
}

/// Whether a signature that [`signed`] has accepted was made at this origin.
pub(crate) fn signed_at(signature: &StaffSignature, challenge: &str, origin: &str) -> bool {
    decode(&signature.client_data_json)
        .is_some_and(|client| starts_at(&client, "webauthn.get", challenge, origin))
}

/// Whether the key has signed some challenge at one of the two origins: then a signature that
/// does not fit covers another content.
pub(crate) fn genuine(signature: &StaffSignature, public: &[u8], trust: &Trust) -> bool {
    let client = decode(&signature.client_data_json);
    let challenge = client.as_deref().and_then(|client| {
        let rest = client.strip_prefix(br#"{"type":"webauthn.get","challenge":""#)?;
        let text = core::str::from_utf8(rest).ok()?;
        text.split_once('"')
            .map(|(challenge, _)| challenge.to_owned())
    });
    challenge.is_some_and(|challenge| signed(signature, &challenge, public, trust))
}

/// Whether the data of the authenticator is for this relying party and carries these marks.
fn marked(authenticator: &[u8], marks: u8, trust: &Trust) -> bool {
    let party = Hash::of(trust.relying_party.as_bytes());
    authenticator.len() >= 37
        && authenticator.starts_with(party.as_bytes())
        && authenticator.get(32).is_some_and(|m| m & marks == marks)
}

/// The signature counter in the data of the authenticator. Trust it only once [`signed`] said yes.
pub(crate) fn counter(signature: &StaffSignature) -> Option<u32> {
    let data = decode(&signature.authenticator_data)?;
    Some(u32::from_be_bytes(data.get(33..37)?.try_into().ok()?))
}

/// Whether the key with this public key has signed this challenge, at one of the two origins,
/// with presence and check of the person.
pub(crate) fn signed(
    signature: &StaffSignature,
    challenge: &str,
    public: &[u8],
    trust: &Trust,
) -> bool {
    let parts = (
        decode(&signature.authenticator_data),
        decode(&signature.client_data_json),
        decode(&signature.signature),
    );
    let (Some(authenticator), Some(client), Some(proof)) = parts else {
        return false;
    };
    if authenticator.len() > MAX_BYTES || client.len() > MAX_BYTES {
        return false;
    }
    let data = [authenticator.as_slice(), Hash::of(&client).as_bytes()].concat();
    from_origin(&client, "webauthn.get", challenge, trust)
        && marked(&authenticator, PRESENT_AND_CHECKED, trust)
        && UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, public)
            .verify(&data, &proof)
            .is_ok()
}

/// A new credential that was checked.
pub(crate) struct Registered {
    pub(crate) credential: Vec<u8>,
    pub(crate) public: Vec<u8>,
    pub(crate) thumbprint: [u8; 32],
    pub(crate) model: String,
}

/// The credential ID that stands in the data of the authenticator.
fn credential_in(authenticator: &[u8]) -> Option<&[u8]> {
    let length = authenticator.get(53..55)?;
    let length = usize::from(u16::from_be_bytes(length.try_into().ok()?));
    authenticator.get(55..55_usize.checked_add(length)?)
}

/// Checks a registration: its challenge and origin, the maker's proof that the caller got for
/// it, the marks, and that credential and key are those that the maker has signed.
pub(crate) fn registered(
    registration: &StaffKeyRegistration,
    challenge: &str,
    attested: impl FnOnce(&[u8], &[u8; 32]) -> Option<Attested>,
    trust: &Trust,
) -> Option<Registered> {
    let client = decode(&registration.client_data_json)?;
    let credential = decode(&registration.credential_id)?;
    let public = decode(&registration.public_key)?;
    let statement = decode(&registration.attestation_object)?;
    if client.len() > MAX_BYTES || !from_origin(&client, "webauthn.create", challenge, trust) {
        return None;
    }
    let proven = attested(&statement, Hash::of(&client).as_bytes())?;
    let marks = PRESENT_AND_CHECKED | HOLDS_CREDENTIAL;
    let fits = marked(&proven.authenticator_data, marks, trust)
        && credential_in(&proven.authenticator_data) == Some(credential.as_slice())
        && proven.public_key == public;
    let thumbprint = PersonKey::new(&public).ok()?.thumbprint();
    fits.then(|| Registered {
        credential,
        public,
        thumbprint: *thumbprint.as_bytes(),
        model: proven.model,
    })
}
