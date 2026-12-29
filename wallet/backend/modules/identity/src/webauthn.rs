// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a browser and its authenticator send with a passkey (WebAuthn). The signature itself is
//! checked by the caller.

use serde_json::Value;

use crate::secrets::url64;
use crate::verify::sha256;

/// The authenticator has seen a person and has checked who it is.
const PRESENT_AND_CHECKED: u8 = 0x01 | 0x04;
/// The data holds a new credential.
const HAS_CREDENTIAL: u8 = 0x40;

/// What the data of an authenticator says.
pub(crate) struct Authenticator {
    pub(crate) counter: u32,
    /// The credential that is made, only at the making of a passkey.
    pub(crate) credential: Option<String>,
}

/// The one-time number that the data of the browser names, if it is of this kind and origin.
pub(crate) fn client_data(bytes: &[u8], kind: &str, origin: &str) -> Option<String> {
    let data: Value = serde_json::from_slice(bytes).ok()?;
    let text = |name: &str| data.get(name).and_then(Value::as_str);
    let inside = match data.get("crossOrigin") {
        None => true,
        Some(crossed) => crossed.as_bool() == Some(false),
    };
    if text("type") != Some(kind) || text("origin") != Some(origin) || !inside {
        return None;
    }
    text("challenge").map(str::to_owned)
}

/// The data of an authenticator of this site that has checked its owner (`IDN-025`).
pub(crate) fn authenticator(bytes: &[u8], site: &str) -> Option<Authenticator> {
    let (hash, rest) = bytes.split_first_chunk::<32>()?;
    let (&flags, rest) = rest.split_first()?;
    let (counter, rest) = rest.split_first_chunk::<4>()?;
    if *hash != sha256(site.as_bytes()) || flags & PRESENT_AND_CHECKED != PRESENT_AND_CHECKED {
        return None;
    }
    let credential = if flags & HAS_CREDENTIAL == 0 {
        None
    } else {
        // Sixteen bytes name the model of the authenticator.
        let (_, rest) = rest.split_first_chunk::<16>()?;
        let (length, rest) = rest.split_first_chunk::<2>()?;
        let id = rest.get(..usize::from(u16::from_be_bytes(*length)))?;
        Some(url64(id)?)
    };
    Some(Authenticator {
        counter: u32::from_be_bytes(*counter),
        credential,
    })
}

/// The head of an attestation object with the attestation `none`, up to its data.
const NONE_HEAD: &[u8] = b"\xa3\x63fmt\x64none\x67attStmt\xa0\x68authData";
/// The head of an ES256 public key, up to its first coordinate.
const ES256_HEAD: &[u8] = &[0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20];
/// What stands before the second coordinate.
const ES256_SECOND: &[u8] = &[0x22, 0x58, 0x20];
/// The data holds extensions.
const HAS_EXTENSIONS: u8 = 0x80;

/// The data of the authenticator and the public key of an attestation object (`IDN-025`).
/// Only the one fixed form with the attestation `none` and an ES256 key is read, byte by byte.
pub(crate) fn attestation(bytes: &[u8]) -> Option<(&[u8], [u8; 65])> {
    let data = match bytes.strip_prefix(NONE_HEAD)? {
        [0x58, length @ 24..=u8::MAX, data @ ..] if data.len() == usize::from(*length) => data,
        [0x59, high @ 1..=u8::MAX, low, data @ ..]
            if data.len() == usize::from(u16::from_be_bytes([*high, *low])) =>
        {
            data
        }
        _ => return None,
    };
    let flags = *data.get(32)?;
    if flags & (HAS_CREDENTIAL | HAS_EXTENSIONS) != HAS_CREDENTIAL {
        return None;
    }
    // The site, the flags, the counter and the model stand before the length of the name.
    let (_, rest) = data.split_first_chunk::<53>()?;
    let (length, rest) = rest.split_first_chunk::<2>()?;
    let key = rest.get(usize::from(u16::from_be_bytes(*length))..)?;
    let (first, rest) = key.strip_prefix(ES256_HEAD)?.split_first_chunk::<32>()?;
    let second: &[u8; 32] = rest.strip_prefix(ES256_SECOND)?.try_into().ok()?;
    let mut point = [4_u8; 65];
    let (_, coordinates) = point.split_first_mut()?;
    let (left, right) = coordinates.split_at_mut_checked(32)?;
    left.copy_from_slice(first);
    right.copy_from_slice(second);
    Some((data, point))
}
