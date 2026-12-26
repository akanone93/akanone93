// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys and the trust of the program, each from a file of its key folder.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use aws_lc_rs::signature::{ED25519, Ed25519KeyPair, KeyPair as _, UnparsedPublicKey};
use configuration::sign::{Cell, KeyList};
use kit_program::part::hex;
use ledger::{ChainKey, ChainSignature, Unavailable};

/// The lines `release-line <hex>`, `loosen-wait <seconds>` and `staff <signer> <key> <hex>`
/// of the file `trust`. Anything else, and anything twice, is refused.
#[must_use]
pub fn trust(folder: &Path, cell: Cell) -> Option<KeyList> {
    let text = std::fs::read_to_string(folder.join("trust")).ok()?;
    let (mut release_line, mut wait, mut keys) = (None, None, BTreeMap::new());
    for line in text.lines().filter(|line| !line.is_empty()) {
        let words: Vec<&str> = line.split(' ').collect();
        let doubled = match words.as_slice() {
            ["release-line", key] => release_line.replace(hex(key)?).is_some(),
            ["loosen-wait", seconds] => wait.replace(seconds.parse().ok()?).is_some(),
            ["staff", signer, id, key] => {
                let of = ((*signer).to_owned(), (*id).to_owned());
                let key = hex(key)?;
                // One key for two persons would let one person sign twice.
                let shared = keys.values().any(|known| *known == key);
                keys.insert(of, key).is_some() || shared
            }
            _ => return None,
        };
        if doubled {
            return None;
        }
    }
    Some(KeyList {
        cell,
        keys,
        release_line: release_line?,
        loosen_wait: Duration::from_secs(wait?),
    })
}

/// A key of Ed25519 from a file with one line `<name> <64 hex>`.
pub struct Seal {
    name: String,
    pair: Ed25519KeyPair,
}

impl Seal {
    /// The key in this file; nothing for any other form.
    #[must_use]
    pub fn read(file: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(file).ok()?;
        let (name, seed) = text.trim_end_matches('\n').split_once(' ')?;
        let pair = Ed25519KeyPair::from_seed_unchecked(&hex(seed)?).ok()?;
        let name = name.to_owned();
        Some(Self { name, pair })
    }
}

impl ChainKey for Seal {
    fn sign<'a>(
        &'a self,
        root: &'a [u8; 32],
    ) -> ledger::Pending<'a, Result<ChainSignature, Unavailable>> {
        let bytes = self.pair.sign(root).as_ref().to_vec();
        let key_name = self.name.clone();
        Box::pin(std::future::ready(Ok(ChainSignature { key_name, bytes })))
    }

    fn verify<'a>(
        &'a self,
        key_name: &'a str,
        root: &'a [u8; 32],
        signature: &'a [u8],
    ) -> ledger::Pending<'a, Result<bool, Unavailable>> {
        let own = UnparsedPublicKey::new(&ED25519, self.pair.public_key().as_ref());
        let good = key_name == self.name && own.verify(root, signature).is_ok();
        Box::pin(std::future::ready(Ok(good)))
    }
}
