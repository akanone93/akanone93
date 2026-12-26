// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The side of an owner of lists (`IDN-054`): the key with which it signs them and how often it
//! makes one. The program that holds the module runs the job; its database keeps the numbers in
//! one row, however many instances run.

use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use kit_db::{Cause, Context, Owner};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_record::{Journal, Record, Signal};

/// How often an owner makes a list; a part refuses once the last one is 5 s old.
pub const PUBLISH_EVERY: Duration = Duration::from_secs(1);

/// Which key is missing where only `ready` keys can sign a token: one does the work and one
/// stands in reserve for the end after a break-in (`IDN-051`).
#[must_use]
pub const fn missing_key(ready: i64) -> Option<&'static str> {
    match ready {
        2.. => None,
        1 => Some("the reserve key is missing: only one token key has been listed long enough"),
        _ => Some("the signing key is missing: no token key has been listed long enough"),
    }
}

/// Says plainly which key is missing and raises the alarm, once for every change. `told` keeps
/// what has been said.
pub async fn watch_keys<M: Owner>(
    (journal, module, boundaries): (&Journal, M, &Boundaries),
    ctx: &mut Context,
    ready: i64,
    told: &mut Option<&'static str>,
) {
    let missing = missing_key(ready);
    if missing == *told {
        return;
    }
    if let Some(what) = missing {
        drop(writeln!(std::io::stderr(), "{what}"));
        let records = [Record::signal(Signal::KeyRefused)];
        let cause = Cause::operation("kit.Alert");
        let boundary = Boundary::new("program.Lists", "key alarm", Moment::BeforeChange);
        boundaries.step_boundary(boundary);
        let written = journal.write_alone(ctx, module, cause, &records).await;
        if written.is_err() {
            return;
        }
    }
    *told = missing;
}

/// The key of the lists of an owner.
pub struct ListSigner {
    key: EcdsaKeyPair,
    random: SystemRandom,
}

impl ListSigner {
    /// The key of the file `list-key` in the folder of keys, a P-256 key as PKCS#8.
    #[must_use]
    #[expect(
        clippy::disallowed_methods,
        reason = "the signature takes the random source of the library"
    )]
    pub fn load(keys: &Path) -> Option<Self> {
        let document = std::fs::read(keys.join("list-key")).ok()?;
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &document).ok()?;
        Some(Self {
            key,
            random: SystemRandom::new(),
        })
    }

    /// The public key as every part installs it.
    #[must_use]
    pub fn public(&self) -> &[u8] {
        self.key.public_key().as_ref()
    }

    /// The signature over these bytes; nothing if it cannot be made.
    #[must_use]
    pub fn sign(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        let signature = self.key.sign(&self.random, bytes).ok()?;
        Some(signature.as_ref().to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::missing_key;

    // Verifies: IDN-051.
    #[test]
    fn a_missing_signing_key_and_a_missing_reserve_are_named() {
        assert!(missing_key(0).is_some_and(|what| what.starts_with("the signing key")));
        assert!(missing_key(1).is_some_and(|what| what.starts_with("the reserve key")));
        assert_eq!(missing_key(2), None);
    }
}
