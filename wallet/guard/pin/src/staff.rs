// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Signatures of the staff: made with a security key over a content that names the digest of
//! what will be done (WebAuthn).

use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use proofs::{Hash, Instant, StaffContent, StaffKind, Text, Word as _};

use crate::PinError;
use crate::store::Tx;
use crate::store::lists::{self, StaffKey};

/// One signature as it was received. Nothing in it is believed.
#[derive(Clone)]
pub struct StaffEvidence {
    /// The exact bytes of the content that was signed.
    pub content: Vec<u8>,
    /// The random value of this signature.
    pub nonce: [u8; 32],
    /// Name of the key, in base64url.
    pub credential: Text,
    /// As the security key gave it.
    pub authenticator_data: Vec<u8>,
    /// As the browser gave it.
    pub client_data_json: Vec<u8>,
    /// ECDSA on P-256 with SHA-256, as the security key gave it.
    pub signature: Vec<u8>,
}

/// Where staff sign.
#[derive(Clone)]
pub struct WebPlace {
    /// Address of the page, such as `https://ops.example`.
    pub origin: String,
    /// The name to which the keys are bound.
    pub rp_id: String,
}

/// The two places that count: every signature is given in one of them.
#[derive(Clone)]
pub struct WebPlaces {
    /// The operations portal.
    pub portal: WebPlace,
    /// The safety console.
    pub console: WebPlace,
}

/// The longest accepted answer of an authenticator or browser, in bytes.
const MOST: usize = 4096;

/// A signature that was checked.
pub(crate) struct Signer {
    pub(crate) key: StaffKey,
    /// It was given in the safety console.
    pub(crate) in_console: bool,
}

impl Signer {
    pub(crate) fn has(&self, right: &str) -> bool {
        self.key.rights.iter().any(|held| held == right)
    }
}

/// What the signed content must say.
pub(crate) struct Order<'a> {
    pub(crate) kind: StaffKind,
    /// None where every operation counts that writes this content.
    pub(crate) op: Option<&'a str>,
    /// ID of the object; the content may name a version behind it.
    pub(crate) object: &'a str,
    /// The complete content whose digest was signed.
    pub(crate) complete: &'a [u8],
}

/// Checks every signature over the same content, in the order in which they came.
///
/// # Errors
/// [`PinError::ProofInvalid`] if one does not hold, its key may not be used now, the content is
/// about something else, or two contents differ.
pub(crate) async fn check(
    tx: &Tx<'_>,
    signatures: &[StaffEvidence],
    order: &Order<'_>,
    places: &WebPlaces,
    now: Instant,
) -> Result<Vec<Signer>, PinError> {
    let first = signatures.first().ok_or(PinError::ProofInvalid)?;
    let content = StaffContent::read(&first.content).map_err(|_| PinError::ProofInvalid)?;
    let fits = content.kind == order.kind
        && order.op.is_none_or(|op| content.op.as_str() == op)
        && names(content.reference.as_str(), order.object)
        && content.compare(order.complete).is_ok()
        && content.not_before <= now
        && now < content.expires;
    if !fits {
        return Err(PinError::ProofInvalid);
    }
    let mut signers = Vec::new();
    for signature in signatures {
        if signature.content != first.content {
            return Err(PinError::ProofInvalid);
        }
        let key = lists::staff_key(tx, &signature.credential, now)
            .await?
            .ok_or(PinError::ProofInvalid)?;
        let in_console = signature
            .place(&content, &key, places)
            .ok_or(PinError::ProofInvalid)?;
        signers.push(Signer { key, in_console });
    }
    Ok(signers)
}

/// The ID itself, or the ID and behind a sign that no ID contains its version.
fn names(reference: &str, object: &str) -> bool {
    reference.strip_prefix(object).is_some_and(|version| {
        version.is_empty() || version.starts_with([';', ':', '/', '@', '#', ' '])
    })
}

impl StaffEvidence {
    /// Whether the signature holds, and whether it was given in the safety console.
    fn place(&self, content: &StaffContent, key: &StaffKey, places: &WebPlaces) -> Option<bool> {
        let short = self.authenticator_data.len() <= MOST && self.client_data_json.len() <= MOST;
        let challenge = content.challenge(&self.nonce).ok().filter(|_| short)?;
        let is_at = |place: &WebPlace| {
            is_answer(&self.client_data_json, challenge, &place.origin)
                && is_present(&self.authenticator_data, &place.rp_id)
        };
        let in_console = is_at(&places.console);
        if !in_console && !is_at(&places.portal) {
            return None;
        }
        let client = Hash::of(&self.client_data_json);
        let signed = [self.authenticator_data.as_slice(), client.as_bytes()].concat();
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, key.public)
            .verify(&signed, &self.signature)
            .ok()?;
        Some(in_console)
    }
}

/// The check of WebAuthn for a receiver without a reader of JSON: the beginning has one form,
/// and a page inside another one is refused.
fn is_answer(client_data: &[u8], challenge: Hash, origin: &str) -> bool {
    let start = format!(
        r#"{{"type":"webauthn.get","challenge":"{}","origin":"{origin}""#,
        challenge.write()
    );
    let rest = client_data.strip_prefix(start.as_bytes());
    let rest = rest.map(|rest| {
        rest.strip_prefix(br#","crossOrigin":false"#)
            .unwrap_or(rest)
    });
    // What a browser adds later stands behind a comma; `crossOrigin` is always the first.
    rest.is_some_and(|rest| {
        rest == b"}"
            || (rest.starts_with(b",")
                && !rest.starts_with(br#","crossOrigin""#)
                && !rest.starts_with(br#","topOrigin""#))
    })
}

/// The hash of the name, then a byte of marks: the person was there, and the key has checked
/// that it is its owner.
fn is_present(authenticator_data: &[u8], rp_id: &str) -> bool {
    const PRESENT_AND_CHECKED: u8 = 0b101;
    let marks = authenticator_data
        .strip_prefix(Hash::of(rp_id.as_bytes()).as_bytes())
        .filter(|rest| rest.len() >= 5)
        .and_then(|rest| rest.first());
    marks.is_some_and(|marks| marks & PRESENT_AND_CHECKED == PRESENT_AND_CHECKED)
}
