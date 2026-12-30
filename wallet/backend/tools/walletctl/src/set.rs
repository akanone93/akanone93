// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed release that a cell is built from: the first staff key list, the country pack
//! with its base, and the first documents. Every file is checked before anything is changed.

use std::path::Path;
use std::sync::Arc;

use configuration::first::FirstSet;
use configuration::pack::Pack;
use configuration::sign::{Cell, KeyList, Signature, Trust as _, Unreachable};
use configuration::sign::{Changes, Outcome, Pending, Proposal};
use configuration::{Configuration, Reader};
use kit_ids::{Instant, StaffChangeId, SystemClock, SystemRandom};
use kit_program::part::hex;
use serde_json::Value;

use crate::Fault;
use crate::plan::New;

/// The longest file of a release that is read.
const LONGEST: u64 = 16 * 1024 * 1024;
/// The signed files. The base is there only where the pack stands on one.
const PACK: &str = "pack.json";
const BASE: &str = "base.json";
const TRUST: &str = "trust";
const FIRST: &str = "first.json";

/// What the release line signs for the first staff key list: the bytes say for which cell.
#[must_use]
pub fn file_message(cell: &Cell, content: &[u8]) -> Vec<u8> {
    let mut message = format!(
        "wallet-first-staff-keys-v1\n{}\n{}\n{}\n",
        cell.id, cell.institution, cell.environment
    )
    .into_bytes();
    message.extend_from_slice(content);
    message
}

/// The checked release.
pub(crate) struct Release {
    pub(crate) module: Configuration,
    pub(crate) first: FirstSet,
    /// Each file with its signature, as the programs read them.
    pub(crate) files: Vec<(&'static str, Vec<u8>)>,
}

fn refused(what: &str) -> Fault {
    Fault::Release(what.to_owned())
}

fn file(folder: &Path, name: &str) -> Result<Vec<u8>, Fault> {
    let path = folder.join(name);
    let known = std::fs::metadata(&path).map_err(|_| refused(name))?;
    if !known.is_file() || known.len() > LONGEST {
        return Err(refused(name));
    }
    std::fs::read(path).map_err(|_| refused(name))
}

/// A signature is one line of hexadecimal text beside its file.
fn signature(folder: &Path, name: &str) -> Result<(Vec<u8>, Vec<u8>), Fault> {
    let beside = format!("{name}.sig");
    let text = file(folder, &beside)?;
    let bytes = std::str::from_utf8(&text).ok();
    let bytes = bytes.and_then(|text| hex(text.trim_end()));
    Ok((bytes.ok_or_else(|| refused(&beside))?, text))
}

/// Nobody is asked: the first documents carry their signatures.
struct Nobody;

impl Changes for Nobody {
    fn prepare(&self, _: Proposal) -> Pending<'_, StaffChangeId> {
        Box::pin(std::future::ready(Err(Unreachable)))
    }
    fn outcome(&self, _: StaffChangeId) -> Pending<'_, Outcome> {
        Box::pin(std::future::ready(Err(Unreachable)))
    }
}

/// The first documents from their file.
#[must_use]
pub fn first_set(bytes: &[u8]) -> Option<FirstSet> {
    let value = configuration::json::parse(bytes)?;
    let object = value.as_object().filter(|object| object.len() == 6)?;
    let text = |value: &Value, name: &str| Some(value.get(name)?.as_str()?.to_owned());
    let list = |name: &str| object.get(name)?.as_array();
    let documents = list("documents")?.iter().map(|one| {
        let content = configuration::json::canonical(one.get("content")?);
        let known = one.as_object()?.len() == 3;
        known.then_some((text(one, "kind")?, text(one, "name")?, content.into_bytes()))
    });
    let signatures = list("signatures")?.iter().map(|one| {
        let known = one.as_object()?.len() == 4;
        known.then_some(Signature {
            signer: text(one, "signer")?,
            key_id: text(one, "key")?,
            bytes: hex(&text(one, "signature")?)?,
            signed_at: Instant::parse(&text(one, "signedAt")?).ok()?,
        })
    });
    Some(FirstSet {
        release: text(&value, "release")?,
        not_before: Instant::parse(&text(&value, "notBefore")?).ok()?,
        author: text(&value, "author")?,
        reason: text(&value, "reason")?,
        documents: documents.collect::<Option<Vec<_>>>()?,
        signatures: signatures.collect::<Option<Vec<_>>>()?,
    })
}

/// The first staff key list, signed by the release line that the call names. The list may name
/// no other release line.
fn trust(new: &New) -> Result<(KeyList, Vec<u8>), Fault> {
    let bytes = file(&new.release, TRUST)?;
    let (signed, _) = signature(&new.release, TRUST)?;
    let line = KeyList {
        cell: new.cell.clone(),
        keys: std::collections::BTreeMap::new(),
        release_line: new.release_line.clone(),
        loosen_wait: core::time::Duration::ZERO,
    };
    if !line.pack_signed(&file_message(&new.cell, &bytes), &signed) {
        return Err(refused("trust: signature"));
    }
    let list = engine_part::trust(&new.release, new.cell.clone());
    let list = list.ok_or_else(|| refused(TRUST))?;
    if list.release_line != new.release_line {
        return Err(refused("trust: release line"));
    }
    Ok((list, bytes))
}

pub(crate) fn read(new: &New) -> Result<Release, Fault> {
    let (list, keys) = trust(new)?;
    let mut files = vec![(TRUST, keys)];
    let pack = file(&new.release, PACK)?;
    let (pack_signed, text) = signature(&new.release, PACK)?;
    files.extend([(PACK, pack.clone()), ("pack.json.sig", text)]);
    let base = if new.release.join(BASE).exists() {
        let base = file(&new.release, BASE)?;
        let (signed, text) = signature(&new.release, BASE)?;
        files.extend([(BASE, base.clone()), ("base.json.sig", text)]);
        Some((base, signed))
    } else {
        None
    };
    let base = base.as_ref().map(|(b, s)| (b.as_slice(), s.as_slice()));
    let pack = Pack::load_signed((&pack, &pack_signed), base, &list)
        .map_err(|found| Fault::Release(found.join("; ")))?;
    if pack.country != new.setup.country {
        return Err(refused("pack: the country"));
    }
    let first = file(&new.release, FIRST)?;
    let first = first_set(&first).ok_or_else(|| refused(FIRST))?;
    let clock = Arc::new(SystemClock);
    let compiler = engine_part::Compiler {
        pack: pack.clone(),
        clock: clock.clone(),
        currency: new.currency,
    };
    let reader = Reader::empty(pack, Arc::new(compiler), clock.clone(), Arc::new(list));
    let (random, nobody) = (Arc::new(SystemRandom), Arc::new(Nobody));
    let module = Configuration::new(Arc::new(reader), clock, random, nobody);
    let checked = module.check_first(&first);
    checked.map_err(|found| Fault::Release(found.join("; ")))?;
    Ok(Release {
        module,
        first,
        files,
    })
}
