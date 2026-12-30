// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys that each program finds in its own folder. A repeat keeps every key that is there:
//! a second key would make unreadable what the first one has sealed.

use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::Path;

use aws_lc_rs::rand::SystemRandom as LibraryRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use kit_ids::{Random as _, SystemRandom};
use kit_program::publish::ListSigner;
use zeroize::Zeroizing;

use crate::Fault;

/// How a key stands in its file.
#[derive(Clone, Copy)]
enum Form {
    /// One line of 64 signs.
    Bare,
    /// Each word with a key of its own.
    Lines(&'static [&'static str]),
    /// A P-256 key as PKCS#8.
    Document,
}

const MODULE: Form = Form::Lines(&["mark", "seal"]);

/// The secret files of every program that a cell runs. The PIN service, the guard and the
/// watch make their keys themselves in their key ceremony.
const SECRETS: &[(&str, &str, Form)] = &[
    ("engine", "chain", Form::Lines(&["chain-1"])),
    ("engine", "instruction", Form::Lines(&["instruction-1"])),
    ("people", "module", MODULE),
    ("people", "persons", Form::Lines(&["1"])),
    ("risk", "module", MODULE),
    ("staffing", "module", Form::Bare),
    ("staffing", "list-key", Form::Document),
    ("identity", "module", Form::Lines(&["hash", "seal"])),
    ("identity", "list-key", Form::Document),
    ("accounts", "module", MODULE),
    ("agents", "module", MODULE),
    ("business", "module", MODULE),
    ("cards", "module", MODULE),
    ("lending", "module", MODULE),
    ("marketplace", "module", MODULE),
    ("merchants", "module", MODULE),
    ("operations", "module", MODULE),
    ("payments", "module", MODULE),
    ("savings", "module", MODULE),
    ("transfers", "module", MODULE),
];

/// The programs that check signatures of staff persons.
const TRUSTING: [&str; 4] = ["engine", "risk", "staff", "people"];

pub(crate) fn hex(bytes: &[u8]) -> String {
    let halves = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    halves
        .filter_map(|half| char::from_digit(half.into(), 16))
        .collect()
}

fn content(form: Form) -> Option<Zeroizing<Vec<u8>>> {
    let line = |name: &str| {
        let mut key = Zeroizing::new([0_u8; 32]);
        SystemRandom.fill(key.as_mut());
        let text = Zeroizing::new(hex(key.as_ref()));
        let gap = if name.is_empty() { "" } else { " " };
        Zeroizing::new(format!("{name}{gap}{}\n", *text))
    };
    let mut bytes = Zeroizing::new(Vec::with_capacity(512));
    match form {
        Form::Bare => bytes.extend_from_slice(line("").as_bytes()),
        Form::Lines(names) => {
            for name in names {
                bytes.extend_from_slice(line(name).as_bytes());
            }
        }
        Form::Document => {
            #[expect(
                clippy::disallowed_methods,
                reason = "a key is made with the random source of the library"
            )]
            let random = LibraryRandom::new();
            let made = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random);
            bytes.extend_from_slice(made.ok()?.as_ref());
        }
    }
    Some(bytes)
}

/// Writes a file that only its owner reads. It appears complete or not at all.
fn store(path: &Path, content: &[u8]) -> std::io::Result<()> {
    if path.try_exists()? {
        return Ok(());
    }
    let next = path.with_extension("next");
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true).mode(0o600);
    let mut file = options.open(&next)?;
    file.write_all(content)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&next, path)?;
    let folder = path.parent().map_or_else(|| File::open("."), File::open)?;
    folder.sync_all()
}

/// The public half of the chain key, with which anybody proves a copy of the ledger.
fn chain_public(engine: &Path) -> Option<String> {
    let text = Zeroizing::new(std::fs::read_to_string(engine.join("chain")).ok()?);
    let (name, seed) = text.trim_end().split_once(' ')?;
    let seed = Zeroizing::new(kit_program::part::hex(seed)?);
    let pair = Ed25519KeyPair::from_seed_unchecked(&seed).ok()?;
    Some(format!("{name} {}\n", hex(pair.public_key().as_ref())))
}

/// The public keys of the lists of ended sessions and of staff rights.
fn list_keys(folder: &Path) -> Option<String> {
    let public = |program: &str| Some(hex(ListSigner::load(&folder.join(program))?.public()));
    let (identity, staff) = (public("identity")?, public("staffing")?);
    Some(format!("identity {identity}\nstaff {staff}\n"))
}

/// Makes every key that is missing, and the files with public keys that follow from them.
pub(crate) fn make(folder: &Path, trust: &[u8]) -> Result<(), Fault> {
    let unwritten = |_| Fault::Keys("a file cannot be written");
    let mut private = std::fs::DirBuilder::new();
    private.recursive(true).mode(0o700);
    for (program, name, form) in SECRETS {
        let own = folder.join(program);
        private.create(&own).map_err(unwritten)?;
        let path = own.join(name);
        if !path.exists() {
            let content = content(*form).ok_or(Fault::Keys("a key cannot be made"))?;
            store(&path, &content).map_err(unwritten)?;
        }
    }
    for program in TRUSTING {
        let own = folder.join(program);
        private.create(&own).map_err(unwritten)?;
        store(&own.join("trust"), trust).map_err(unwritten)?;
    }
    let unread = Fault::Keys("a key that is there cannot be read");
    let chain = chain_public(&folder.join("engine"));
    let (chain, lists) = chain.zip(list_keys(folder)).ok_or(unread)?;
    let shared = folder.join("public");
    private.create(&shared).map_err(unwritten)?;
    store(&shared.join("chain"), chain.as_bytes()).map_err(unwritten)?;
    store(&shared.join("lists"), lists.as_bytes()).map_err(unwritten)
}
