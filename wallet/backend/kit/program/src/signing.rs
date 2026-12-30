// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signing of session tokens with a key that the program is given. The module chooses the
//! name of the key (`IDN-051`); the program holds the key of this name or signs nothing.

use std::path::PathBuf;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use kit_contract::Module;
use kit_ids::{Instant, Random as _};
use kit_request::{Home, Part};
use proofs::{Algorithm, Common, Draft, Kind, Text, Word as _};

/// The keys that sign session tokens: in the folder of keys, one file `token-<name>` for each
/// name, a private key of P-256 as PKCS #8.
pub struct TokenKeys {
    folder: PathBuf,
    home: Home,
}

/// A name of a key that names a file of the folder and nothing else.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl TokenKeys {
    /// The keys of this program.
    #[must_use]
    pub fn new(folder: PathBuf, home: Home) -> Self {
        Self { folder, home }
    }

    /// The parts that may see a token: every part that serves a module.
    fn audience(&self) -> Option<Vec<Text>> {
        let mut all: Vec<String> = Module::ALL
            .iter()
            .filter_map(|module| Part::home(*module))
            .map(|part| self.home.identity(part))
            .collect();
        all.sort_unstable();
        all.dedup();
        all.iter().map(|name| Text::read(name).ok()).collect()
    }

    /// The compact statement of these members, made at `at` for `life` milliseconds. Nothing
    /// without the key of this name, a random ID, or a form that a receiver would take.
    #[must_use]
    pub fn sign<T: Kind>(&self, name: &str, at: Instant, life: u64, body: &T) -> Option<String> {
        if !plain(name) {
            return None;
        }
        let document = std::fs::read(self.folder.join(format!("token-{name}"))).ok()?;
        let algorithm = &ECDSA_P256_SHA256_FIXED_SIGNING;
        let key = EcdsaKeyPair::from_pkcs8(algorithm, &document).ok()?;
        let mut id = [0; 16];
        kit_ids::SystemRandom.fill(&mut id);
        let made = u64::try_from(at.unix_millis()).ok()?;
        let common = Common {
            iss: Text::read(&self.home.identity(self.home.part)).ok()?,
            aud: self.audience()?,
            cell: proofs::CellId::read(&self.home.cell.to_string()).ok()?,
            env: self.home.env,
            iat: proofs::Instant::from_millis(made).ok()?,
            exp: proofs::Instant::from_millis(made.checked_add(life)?).ok()?,
            jti: Text::read(&format!("{:032x}", u128::from_be_bytes(id))).ok()?,
        };
        let kid = Text::read(name).ok()?;
        let draft = Draft::new::<T>(Algorithm::Es256, &kid, &common, body).ok()?;
        #[expect(
            clippy::disallowed_methods,
            reason = "the signature takes the generator of the library itself"
        )]
        let random = SystemRandom::new();
        let signature = key.sign(&random, draft.bytes()).ok()?;
        let statement = draft.sign(signature.as_ref()).ok()?;
        Some(statement.as_str().to_owned())
    }
}
