// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys that check session tokens, as a copy of the lists of their owners holds them.

use proofs::{Algorithm, Key, Keys, Session, StaffSession, Word as _};

use crate::pass::Setup;

/// One key of tokens as a copy holds it: owner, name, public key, and whether it has ended.
pub(crate) type TokenKey = (String, String, Option<Vec<u8>>, bool);

/// The keys of tokens: those of the lists, as soon as a list has told any, so that a key that an
/// owner has ended does not count from the installation either; those of the installation
/// before. Nothing if a key of the lists cannot be read.
#[cfg(feature = "store")]
pub(crate) fn token_keys(setup: &Setup, installed: &Keys, told: &[TokenKey]) -> Option<Keys> {
    if told.is_empty() {
        return Some(installed.clone());
    }
    read_keys(setup, told)
}

/// The keys that have not ended; nothing if one cannot be read.
pub(crate) fn read_keys(setup: &Setup, told: &[TokenKey]) -> Option<Keys> {
    let cell = proofs::CellId::read(&setup.home.cell.to_string()).ok()?;
    let env = setup.home.env;
    let live = told.iter().filter(|(.., ended)| !ended);
    let keys = live.map(|(owner, name, public, _)| {
        let name = proofs::Text::read(name).ok()?;
        let public = public.as_deref()?;
        let issuer = |text: &str| proofs::Text::read(text).ok();
        let algorithm = Algorithm::Es256;
        if owner == "identity" {
            let issuer = issuer(&setup.identity_issuer)?;
            Key::new::<Session>(name, algorithm, issuer, cell.clone(), env, public).ok()
        } else {
            let issuer = issuer(&setup.staff_issuer)?;
            Key::new::<StaffSession>(name, algorithm, issuer, cell.clone(), env, public).ok()
        }
    });
    Keys::new(keys.collect::<Option<Vec<_>>>()?).ok()
}
