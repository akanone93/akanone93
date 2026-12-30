// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `wallet-verify <archive> <last root> <cell> <env> <audience>
//! <watch identity> <watch key name> <watch public key>
//! <second identity> <second key name> <second public key>`
//!
//! Checks a copy of the archive with public keys alone (SAF-024). The keys are Ed25519, in hex.
//! The number of the last root comes from the second place.

use std::io::Write as _;
use std::process::ExitCode;

use proofs::{Algorithm, CellId, Env, Key, Keys, Kind, Root, Text, Witness, Word};
use wallet_verify::Folder;
use wallet_verify::roots::{Public, Stamp, verify};

fn read<T: Word>(text: &str) -> Option<T> {
    T::read(text).ok()
}

fn side<T: Kind>(
    audience: &str,
    cell: &CellId,
    env: Env,
    three: &[String],
) -> Option<(Stamp, Keys)> {
    let [issuer, kid, public] = three else {
        return None;
    };
    let public: Option<Vec<u8>> = public
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok())
        .collect();
    let stamp = Stamp {
        issuer: read(issuer)?,
        audience: read::<Text>(audience)?,
        cell: cell.clone(),
        env,
    };
    let key = Key::new::<T>(
        read(kid)?,
        Algorithm::EdDsa,
        stamp.issuer.clone(),
        cell.clone(),
        env,
        &public?,
    );
    Some((stamp, Keys::new(vec![key.ok()?]).ok()?))
}

fn run(arguments: &[String]) -> Option<Result<(), String>> {
    let [archive, last, cell, env, audience, rest @ ..] = arguments else {
        return None;
    };
    let (cell, env) = (read::<CellId>(cell)?, read::<Env>(env)?);
    let (watch, second) = rest.split_at_checked(3)?;
    let public = Public {
        watch: side::<Root>(audience, &cell, env, watch)?,
        second: side::<Witness>(audience, &cell, env, second)?,
    };
    let last = read::<u64>(last)?;
    let checked = verify(&Folder(archive.into()), &public, last);
    Some(checked.map_err(|unfit| {
        let after = unfit.after.map_or(0, proofs::Instant::as_millis);
        format!(
            "root {} does not fit ({}); the last good minute is {after}",
            unfit.root, unfit.fault
        )
    }))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (code, line) = match run(&arguments) {
        Some(Ok(())) => (ExitCode::SUCCESS, "the archive fits".to_owned()),
        Some(Err(unfit)) => (ExitCode::FAILURE, unfit),
        None => (
            ExitCode::from(2),
            "arguments are wrong: see the source of this program".to_owned(),
        ),
    };
    if writeln!(std::io::stdout(), "{line}").is_err() {
        return ExitCode::FAILURE;
    }
    code
}
