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
