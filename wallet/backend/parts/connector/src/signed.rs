// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A signed release of `configuration` in a file, in the form of the answer of
//! `config.WatchSnapshots`, with the signature of the release line beside it. Shared by the
//! programs of `parts` that read one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use configuration::sign::{
    Cell, Content, KeyList, Member, Signature, Trust as _, digest_of, signed,
};
use configuration::{ConfigReleaseEvidence, ConfigSnapshot, WatchSnapshotsResponse};
use kit_contract::Wire as _;
use kit_program::part::hex;

use crate::bytes::unbase64;

/// Longer releases are not read.
const MAX_BYTES: usize = 256 * 1024;

/// What two persons and the release line have signed for this cell.
pub(crate) struct Proven {
    pub(crate) content: Content,
    pub(crate) signatures: Vec<Signature>,
    pub(crate) members: Vec<Member>,
}

/// Where the signature of the release line over this file stands.
pub(crate) fn signature(of: &Path) -> PathBuf {
    let mut name = of.as_os_str().to_owned();
    name.push(".sig");
    PathBuf::from(name)
}

/// The lines `release-line <hex>`, `loosen-wait <seconds>` and `staff <signer> <key> <hex>`
/// of the file `trust`. Anything else, and anything twice, is refused.
pub(crate) fn trust(folder: &Path, cell: Cell) -> Option<KeyList> {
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

/// The release in this file; nothing if a signature is missing or foreign.
pub(crate) fn load(file: &Path, trust: &KeyList) -> Option<Proven> {
    let bytes = std::fs::read(file).ok().filter(|b| b.len() <= MAX_BYTES)?;
    let line = std::fs::read_to_string(signature(file)).ok()?;
    let line = hex(line.strip_suffix('\n').unwrap_or(&line))?;
    if !trust.pack_signed(&bytes, &line) {
        return None;
    }
    let value: kit_contract::Value = serde_json::from_slice(&bytes).ok()?;
    let answer = WatchSnapshotsResponse::accept(value).ok()?;
    let [snapshot] = answer.snapshots.as_slice() else {
        return None;
    };
    let [evidence] = snapshot.evidence.as_slice() else {
        return None;
    };
    proven(snapshot, evidence, trust)
}

fn proven(
    snapshot: &ConfigSnapshot,
    evidence: &ConfigReleaseEvidence,
    trust: &KeyList,
) -> Option<Proven> {
    if evidence.cell_id != trust.cell.id {
        return None;
    }
    let mut members = Vec::new();
    for member in &evidence.members {
        let document = snapshot.documents.iter().find(|d| {
            (&d.kind, &d.name, d.number) == (&member.kind, &member.name, member.number)
        })?;
        members.push(Member {
            kind: member.kind.as_str().to_owned(),
            name: member.name.as_str().to_owned(),
            number: i64::try_from(member.number).ok()?,
            content: unbase64(document.content.as_str())?,
            author: member.author_id.to_string(),
        });
    }
    let signatures = evidence.signatures.iter().map(|s| {
        Some(Signature {
            signer: s.signer_id.to_string(),
            key_id: s.key_id.as_str().to_owned(),
            bytes: unbase64(s.signature.as_str())?,
            signed_at: s.signed_at,
        })
    });
    let signatures = signatures.collect::<Option<Vec<_>>>()?;
    let content = Content {
        release: evidence.release_id.to_string(),
        digest: digest_of(&members),
        not_before: evidence.not_before,
        effect: evidence.effect,
    };
    let authors: BTreeSet<&str> = members.iter().map(|m| m.author.as_str()).collect();
    signed(trust, &content, &authors, &signatures).then_some(Proven {
        content,
        signatures,
        members,
    })
}
