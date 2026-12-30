// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A signed release of a made-up country: the staff key list, the pack with its base and the
//! first documents, in the form that `walletctl cell create` takes.

use std::fmt::Write as _;
use std::path::Path;

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use configuration::first::FirstSet;
use configuration::sign::{Cell, Signature};
use kit_ids::{CellId, Instant};
use serde_json::{Value, json};

/// The cell.
pub const CELL: &str = "cel_01m8qedc00e008000000000001";
/// Its institution.
pub const INSTITUTION: &str = "ins_01m8qedc00e008000000000001";
/// Who wrote the first documents.
pub const AUTHOR: &str = "stf_01m8qedc00e008000000000019";
/// The two staff persons who signed them, each with the number of the key.
pub const SIGNERS: [(&str, u8); 2] = [
    ("stf_01m8qedc00e008000000000011", 11),
    ("stf_01m8qedc00e008000000000012", 12),
];
/// The number of the key of the release line.
pub const RELEASE_LINE: u8 = 7;
/// The currency of its accounts.
pub const CURRENCY: &str = "ETB";
/// When everything was signed.
pub const SIGNED_AT: &str = "2026-01-01T00:00:00.000Z";

const PACK: &str = include_str!("../../../../countries/xv/pack.json");
const BASE: &str = include_str!("../../../../countries/xb/pack.json");

/// Why a release cannot be written.
pub type Refused = Box<dyn std::error::Error + Send + Sync>;

/// Bytes as hexadecimal text.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    let halves = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    halves
        .filter_map(|half| char::from_digit(half.into(), 16))
        .collect()
}

/// The key with this number.
///
/// # Errors
/// Never for a number of this module.
pub fn pair(number: u8) -> Result<Ed25519KeyPair, Refused> {
    Ok(Ed25519KeyPair::from_seed_unchecked(&[number; 32])?)
}

/// The cell as every signature names it.
///
/// # Errors
/// Never for the IDs of this module.
pub fn cell() -> Result<Cell, Refused> {
    Ok(Cell {
        id: CellId::parse(CELL)?,
        institution: INSTITUTION.to_owned(),
        environment: "test".to_owned(),
    })
}

/// The made-up currency of the example country is none that money can be in, and the business
/// day of the ledger needs a zone with a name. A transfer may cost something here, so that the
/// first payment also has a price and its taxes.
fn pack(text: &str) -> String {
    text.replace("minor:XUS", "minor:ETB")
        .replace("<-04>4", "America/La_Paz")
        .replace("\"p2p_transfer\":\"0\"", "\"p2p_transfer\":\"1000\"")
}

fn documents() -> Vec<(&'static str, &'static str, Value)> {
    let since = "2026-01-01T00:00:00.000Z";
    vec![
        (
            "institution",
            "default",
            json!({"legalName": "A", "languages": ["en"], "values": {}}),
        ),
        (
            "fees",
            "std",
            json!({"code": "std", "version": 1, "effectiveFrom": since, "rules": [{
                "code": "p2p", "currency": CURRENCY, "giveBack": "full",
                "when": [{"fact": "movement_type", "in": ["p2p_transfer"]}],
                "charges": [{"code": "transfer", "kind": "fixed", "amount": 500, "payer": "source"}],
            }]}),
        ),
        (
            "limits",
            "std",
            json!({"code": "std", "version": 1, "effectiveFrom": since, "limits": [],
                "ownGroups": [], "ownCurrency": CURRENCY}),
        ),
        (
            "products",
            "main",
            json!({"code": "main", "names": {"en": "Main"}, "currency": CURRENCY,
                "movementTypes": ["p2p_transfer"], "channels": ["app"],
                "levels": ["level1", "level2"], "open": true, "fees": "std", "limits": "std"}),
        ),
    ]
}

/// The first documents with the signatures of these persons.
///
/// # Errors
/// Never for the values of this module.
pub fn first(signers: &[(&str, u8)]) -> Result<FirstSet, Refused> {
    let at = Instant::parse(SIGNED_AT)?;
    let documents = documents().into_iter().map(|(kind, name, content)| {
        let bytes = configuration::json::canonical(&content).into_bytes();
        (kind.to_owned(), name.to_owned(), bytes)
    });
    let mut set = FirstSet {
        release: "cfg_01jv000000e008000000000001".to_owned(),
        not_before: at,
        author: AUTHOR.to_owned(),
        reason: "first documents".to_owned(),
        documents: documents.collect(),
        signatures: Vec::new(),
    };
    let (content, cell) = (set.content(), cell()?);
    for (signer, number) in signers {
        let message = content.message(&cell, signer, at);
        set.signatures.push(Signature {
            signer: (*signer).to_owned(),
            key_id: "key1".to_owned(),
            bytes: pair(*number)?.sign(&message).as_ref().to_vec(),
            signed_at: at,
        });
    }
    Ok(set)
}

/// The file `first.json` of this set.
///
/// # Errors
/// A document that is no JSON.
pub fn first_file(set: &FirstSet) -> Result<String, Refused> {
    let mut documents = Vec::new();
    for (kind, name, content) in &set.documents {
        let content: Value = serde_json::from_slice(content)?;
        documents.push(json!({"kind": kind, "name": name, "content": content}));
    }
    let signatures = set.signatures.iter().map(|one| {
        json!({"signer": one.signer, "key": one.key_id, "signature": hex(&one.bytes),
            "signedAt": one.signed_at.to_string()})
    });
    let file = json!({
        "release": set.release, "notBefore": set.not_before.to_string(), "author": set.author,
        "reason": set.reason, "documents": documents, "signatures": signatures.collect::<Vec<_>>(),
    });
    Ok(configuration::json::canonical(&file))
}

/// The first staff key list.
///
/// # Errors
/// Never for the numbers of this module.
pub fn trust() -> Result<String, Refused> {
    let line = hex(pair(RELEASE_LINE)?.public_key().as_ref());
    let mut text = format!("release-line {line}\nloosen-wait 60\n");
    for (signer, number) in SIGNERS {
        let key = hex(pair(number)?.public_key().as_ref());
        writeln!(text, "staff {signer} key1 {key}")?;
    }
    Ok(text)
}

/// Writes a complete release into this folder.
///
/// # Errors
/// A folder that cannot be written.
pub fn write(folder: &Path) -> Result<(), Refused> {
    std::fs::create_dir_all(folder)?;
    let line = pair(RELEASE_LINE)?;
    let trust = trust()?;
    let message = walletctl::file_message(&cell()?, trust.as_bytes());
    std::fs::write(folder.join("trust"), trust)?;
    std::fs::write(folder.join("trust.sig"), hex(line.sign(&message).as_ref()))?;
    for (name, text) in [("pack.json", PACK), ("base.json", BASE)] {
        let text = pack(text);
        let signature = hex(line.sign(text.as_bytes()).as_ref());
        std::fs::write(folder.join(name), text)?;
        std::fs::write(folder.join(format!("{name}.sig")), signature)?;
    }
    std::fs::write(folder.join("first.json"), first_file(&first(&SIGNERS)?)?)?;
    Ok(())
}

/// The file of `cell create` for this release and this database.
///
/// # Errors
/// Never for the numbers of this module.
pub fn plan(address: &str, database: &str, folder: &Path) -> Result<String, Refused> {
    let line = hex(pair(RELEASE_LINE)?.public_key().as_ref());
    let at = folder.display();
    Ok(format!(
        "cell.id = {CELL}\ncell.environment = test\ncell.institution = {INSTITUTION}\n\
         cell.code = bank-a\ncell.legalName = A\ncell.country = XV\ncell.currency = {CURRENCY}\n\
         cell.organisation = org\ndatabase.address = {address}\ndatabase.name = {database}\n\
         database.administrator = postgres\nkeys.folder = {at}/keys\n\
         release.folder = {at}/release\nrelease.key = {line}\n"
    ))
}
