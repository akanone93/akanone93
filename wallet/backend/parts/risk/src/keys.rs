// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys of the staff that this instance trusts itself for releases of rules (`RSK-032`):
//! the lines `staff <person> <key id> <64 hex>` of the file `trust` in the folder of keys.

use std::collections::BTreeMap;
use std::path::Path;

use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use kit_program::part::hex;

/// The public keys of each person.
#[derive(Default)]
pub(crate) struct Signers(BTreeMap<String, Vec<Vec<u8>>>);

/// The lines of `configuration` in the same file are not this module's.
fn parsed(text: &str) -> Option<Signers> {
    let mut keys = BTreeMap::<String, Vec<Vec<u8>>>::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        match line.split(' ').collect::<Vec<_>>().as_slice() {
            ["release-line" | "loosen-wait", _] => {}
            ["staff", person, _, key] => {
                let key = hex(key)?;
                // One key for two persons would let one person sign twice.
                if keys.values().any(|of| of.contains(&key)) {
                    return None;
                }
                keys.entry((*person).to_owned()).or_default().push(key);
            }
            _ => return None,
        }
    }
    Some(Signers(keys))
}

impl Signers {
    /// Nobody is trusted where the file is missing or has any other form.
    pub(crate) fn read(folder: &Path) -> Self {
        let text = std::fs::read_to_string(folder.join("trust")).ok();
        text.and_then(|text| parsed(&text)).unwrap_or_default()
    }

    pub(crate) fn signed(&self, person: &str, digest: &[u8], signature: &[u8]) -> bool {
        self.0.get(person).is_some_and(|keys| {
            keys.iter().any(|key| {
                UnparsedPublicKey::new(&ED25519, key)
                    .verify(digest, signature)
                    .is_ok()
            })
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::fmt::Write as _;

    use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};

    use super::*;

    // Verifies: RSK-032.
    #[test]
    fn only_a_listed_key_of_that_person_signs() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[3; 32]).unwrap();
        let public = pair.public_key().as_ref();
        let key = public.iter().fold(String::new(), |mut text, byte| {
            write!(text, "{byte:02x}").unwrap();
            text
        });
        let signature = pair.sign(b"digest");
        let signature = signature.as_ref();
        let known = parsed(&format!("loosen-wait 60\nstaff one k {key}\n")).unwrap();
        assert!(known.signed("one", b"digest", signature));
        assert!(!known.signed("two", b"digest", signature));
        assert!(!known.signed("one", b"other", signature));
        assert!(!Signers::default().signed("one", b"digest", signature));
        assert!(parsed(&format!("staff one k {key}\nstaff two k {key}\n")).is_none());
        assert!(parsed("trust everyone\n").is_none());
    }
}
