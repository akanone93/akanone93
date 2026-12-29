// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The full export is sealed for the institution with HPKE (RFC 9180) in base mode: DHKEM(X25519,
//! HKDF-SHA256), HKDF-SHA256 and AES-256-GCM. The export and the name of a part are bound to it,
//! so no part stands in another place.

use rustls::crypto::aws_lc_rs::hpke::DH_KEM_X25519_HKDF_SHA256_AES_256;
use rustls::crypto::hpke::{EncapsulatedSecret, Hpke as _, HpkePrivateKey, HpkePublicKey};
use serde_json::Value;

use crate::secrets::sha256;

/// The name of the part that lists all others.
pub const MANIFEST: &str = "manifest.json";

/// What the seal is for, so that it opens as nothing else.
const INFO: &[u8] = b"wallet full export";
/// The length of the point of the exchange, which stands before the sealed text.
const POINT: usize = 32;

fn bound(export: &str, name: &str) -> String {
    format!("{export}\n{name}")
}

/// Seals a part for the receiver with this public key, with a key of its own for each part.
pub(crate) fn seal(
    receiver: &[u8; 32],
    export: &str,
    name: &str,
    content: &[u8],
) -> Option<Vec<u8>> {
    let public = HpkePublicKey(receiver.to_vec());
    let (point, sealed) = DH_KEM_X25519_HKDF_SHA256_AES_256
        .seal(INFO, bound(export, name).as_bytes(), content, &public)
        .ok()?;
    Some([point.0, sealed].concat())
}

/// Opens one part of an export with the private key of the institution; nothing for another
/// key, export or name, or a changed part.
#[must_use]
pub fn open_export(private: &[u8; 32], export: &str, name: &str, sealed: &[u8]) -> Option<Vec<u8>> {
    let (point, text) = sealed.split_at_checked(POINT)?;
    let point = EncapsulatedSecret(point.to_vec());
    let secret = HpkePrivateKey::from(private.to_vec());
    let aad = bound(export, name);
    DH_KEM_X25519_HKDF_SHA256_AES_256
        .open(&point, INFO, aad.as_bytes(), text, &secret)
        .ok()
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
