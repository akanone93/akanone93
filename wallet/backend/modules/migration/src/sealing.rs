// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The full export is sealed for the institution: X25519, HKDF-SHA-256 and AES-256-GCM. The
//! export and the name of a part are bound to it, so no part stands in another place.

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use aws_lc_rs::agreement::{PrivateKey, UnparsedPublicKey, X25519, agree};
use aws_lc_rs::error::Unspecified;
use aws_lc_rs::hkdf::{HKDF_SHA256, KeyType, Salt};
use kit_ids::Random;
use serde_json::Value;

use crate::secrets::sha256;

/// The name of the part that lists all others.
pub const MANIFEST: &str = "manifest.json";

const PUBLIC: usize = 32;

struct Length;

impl KeyType for Length {
    fn len(&self) -> usize {
        32
    }
}

fn key(shared: &[u8], sender: &[u8], receiver: &[u8]) -> Result<RandomizedNonceKey, Unspecified> {
    let extracted = Salt::new(HKDF_SHA256, b"plux-migration-export").extract(shared);
    let info = [sender, receiver];
    let mut bytes = [0; 32];
    extracted.expand(&info, Length)?.fill(&mut bytes)?;
    RandomizedNonceKey::new(&AES_256_GCM, &bytes)
}

fn bound(export: &str, name: &str) -> String {
    format!("{export}\n{name}")
}

/// Seals a part for the receiver with this public key, with a key of its own for each part.
pub(crate) fn seal(
    random: &dyn Random,
    receiver: &[u8; 32],
    export: &str,
    name: &str,
    content: &[u8],
) -> Option<Vec<u8>> {
    let mut secret = [0; 32];
    random.fill(&mut secret);
    let own = PrivateKey::from_private_key(&X25519, &secret).ok()?;
    let sender = own.compute_public_key().ok()?;
    let peer = UnparsedPublicKey::new(&X25519, receiver);
    let key = agree(&own, peer, Unspecified, |shared| {
        key(shared, sender.as_ref(), receiver)
    })
    .ok()?;
    let mut sealed = content.to_vec();
    let aad = Aad::from(bound(export, name).into_bytes());
    let nonce = key.seal_in_place_append_tag(aad, &mut sealed).ok()?;
    let mut all = sender.as_ref().to_vec();
    all.extend_from_slice(nonce.as_ref());
    all.append(&mut sealed);
    Some(all)
}

/// Opens one part of an export with the private key of the institution; nothing for another
/// key, export or name, or a changed part.
#[must_use]
pub fn open_export(private: &[u8; 32], export: &str, name: &str, sealed: &[u8]) -> Option<Vec<u8>> {
    let own = PrivateKey::from_private_key(&X25519, private).ok()?;
    let receiver = own.compute_public_key().ok()?;
    let (sender, rest) = sealed.split_at_checked(PUBLIC)?;
    let (nonce, text) = rest.split_at_checked(NONCE_LEN)?;
    let peer = UnparsedPublicKey::new(&X25519, sender);
    let key = agree(&own, peer, Unspecified, |shared| {
        key(shared, sender, receiver.as_ref())
    })
    .ok()?;
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let mut text = text.to_vec();
    let aad = Aad::from(bound(export, name).into_bytes());
    let length = key.open_in_place(nonce, aad, &mut text).ok()?.len();
    text.truncate(length);
    Some(text)
}

/// Opens the manifest and checks that every part it lists is there, whole, and no other.
///
/// # Errors
///
/// A code for what is wrong: `receiver`, `manifest`, `missing`, `changed` or `unlisted`.
pub fn verify_export(
    private: &[u8; 32],
    export: &str,
    parts: &[(String, Vec<u8>)],
) -> Result<(), &'static str> {
    let part = |name: &str| parts.iter().find(|p| p.0 == name).map(|p| p.1.as_slice());
    let sealed = part(MANIFEST).ok_or("manifest")?;
    let manifest = open_export(private, export, MANIFEST, sealed).ok_or("receiver")?;
    let manifest: Value = serde_json::from_slice(&manifest).map_err(|_| "manifest")?;
    let files = manifest.get("files").and_then(Value::as_array);
    let files = files.ok_or("manifest")?;
    for file in files {
        let text = |field| file.get(field).and_then(Value::as_str).ok_or("manifest");
        let name = text("name")?;
        let sealed = part(name).ok_or("missing")?;
        let content = open_export(private, export, name, sealed).ok_or("changed")?;
        if sha256(&content) != text("sha256")? {
            return Err("changed");
        }
    }
    let listed = files.len().checked_add(1);
    (listed == Some(parts.len()))
        .then_some(())
        .ok_or("unlisted")
}
