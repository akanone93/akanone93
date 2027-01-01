// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connectors of this program: a signed release of `configuration` in a file, in the form of
//! the answer of `config.WatchSnapshots`, with the signature of the release line beside it. Each
//! document of a connector in it is a registration.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use configuration::sign::{
    Cell, Content, KeyList, Member, Signature, Trust as _, digest_of, signed,
};
use configuration::{ConfigReleaseEvidence, ConfigSnapshot, WatchSnapshotsResponse};
use connectors::{ConnectorUse, OperationKind, OperationSpec, Registration, Rules, Signed};
use kit_contract::Wire as _;
use kit_program::part::hex;
use serde_json::Value as Json;

use crate::bytes::unbase64;

/// Longer releases are not read.
const MAX_BYTES: usize = 256 * 1024;
/// The operations that change nothing; every other one is recorded as an effect.
const READINGS: [&str; 16] = [
    "CheckPayee",
    "GetListEntry",
    "GetPayment",
    "GetRates",
    "GetSimStatus",
    "GetStatement",
    "GetStatus",
    "ListBillers",
    "ListParticipants",
    "LookUpBusiness",
    "LookUpPerson",
    "LookUpReported",
    "ResolveAlias",
    "ScreenParty",
    "ScreenPayment",
    "ValidateReference",
];

/// A release that two persons and the release line have signed for this cell.
pub(crate) struct Release {
    pub(crate) signed: Signed,
    /// Its connectors, each with another ID.
    pub(crate) connectors: Vec<Loaded>,
}

/// One connector of a release.
pub(crate) struct Loaded {
    pub(crate) registration: Registration,
    pub(crate) r#use: ConnectorUse,
    /// The signed document, as the program gets it as its configuration.
    pub(crate) document: String,
    /// Whether the manifest calls the program a simulator, or does not say.
    pub(crate) simulator: bool,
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

/// The release in this file; nothing if a signature is missing or foreign, or if the file
/// holds anything that this program cannot serve.
pub(crate) fn load(file: &Path, trust: &KeyList) -> Option<Release> {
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
    let signed = proven(snapshot, evidence, trust)?;
    let connectors = signed.members.iter().filter(|m| m.kind == "connectors");
    let connectors = connectors.map(|member| registered(&signed, member));
    let connectors: Vec<Loaded> = connectors.collect::<Option<_>>()?;
    let names = connectors.iter().map(|one| &one.registration.connector_id);
    let different = names.collect::<BTreeSet<_>>().len() == connectors.len();
    (different && !connectors.is_empty()).then_some(Release { signed, connectors })
}

fn proven(
    snapshot: &ConfigSnapshot,
    evidence: &ConfigReleaseEvidence,
    trust: &KeyList,
) -> Option<Signed> {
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
    signed(trust, &content, &authors, &signatures).then_some(Signed {
        content,
        signatures,
        members,
    })
}

fn text(value: &Json, name: &str) -> Option<String> {
    value.get(name)?.as_str().map(str::to_owned)
}

fn list<'a>(value: &'a Json, name: &str) -> &'a [Json] {
    value
        .get(name)
        .and_then(Json::as_array)
        .map_or(&[], Vec::as_slice)
}

/// A duration as a manifest writes it, in milliseconds.
fn duration(value: &Json, name: &str) -> Option<u64> {
    let (number, unit) = value.get(name)?.as_str()?.split_once(' ')?;
    let unit = match unit {
        "ms" => 1,
        "s" => 1000,
        "min" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        _ => return None,
    };
    number.parse::<u64>().ok()?.checked_mul(unit)
}

/// An operation without money. One that moves money is not served here.
fn operation(said: &Json) -> Option<OperationSpec> {
    if said.get("value") != Some(&Json::Bool(false)) {
        return None;
    }
    let name = text(said, "name")?;
    let enquiry = match text(said, "enquiry")?.as_str() {
        "supported" => "supported",
        "reversal" => "reversal",
        "statement_only" => "statement_only",
        _ => return None,
    };
    let purposes = list(said, "purposes")
        .iter()
        .map(|p| p.as_str().map(str::to_owned));
    let per_minute = said.get("per_minute")?.get("number")?.as_u64()?;
    Some(OperationSpec {
        kind: if READINGS.contains(&name.as_str()) {
            OperationKind::Reading
        } else {
            OperationKind::Effect
        },
        name,
        main: true,
        enquiry,
        consent: false,
        purposes: purposes.collect::<Option<_>>()?,
        per_minute: u32::try_from(per_minute).ok()?,
        amounts: Vec::new(),
        timeout_ms: duration(said, "timeout")?,
        not_found_after_ms: duration(said, "not_found_after")?,
        kept_for_ms: duration(said, "kept_for")?,
        expected_ms: duration(said, "expected_duration")?,
    })
}

/// The registration of one connector of the release.
fn registered(signed: &Signed, member: &Member) -> Option<Loaded> {
    let document = configuration::json::parse(&member.content)?;
    let manifest = document.get("manifest")?;
    // Callbacks, files, translations and hours have no owner or transport here.
    let unserved = ["files", "translations", "hours"];
    let callbacks = list(manifest, "types")
        .iter()
        .any(|t| !list(t, "callbacks").is_empty() || !list(t, "files").is_empty());
    if callbacks
        || unserved
            .iter()
            .any(|name| !list(&document, name).is_empty())
    {
        return None;
    }
    let types = list(&document, "types")
        .iter()
        .map(|t| t.as_str().map(str::to_owned));
    let operations = list(manifest, "types")
        .iter()
        .flat_map(|t| list(t, "operations"))
        .map(operation);
    let r#use = match text(&document, "use")?.as_str() {
        "active" => ConnectorUse::Active,
        "prepared" => ConnectorUse::Prepared,
        _ => return None,
    };
    let registration = Registration {
        connector_id: text(&document, "connector_id")?,
        types: types.collect::<Option<_>>()?,
        document_id: signed.content.release.clone(),
        digest: <[u8; 32]>::try_from(digest(&SHA256, &member.content).as_ref()).ok()?,
        program: text(&document, "program")?,
        gate: text(&document, "gate")?,
        version: text(&document, "version")?,
        build_id: <[u8; 32]>::try_from(hex(&text(&document, "build_id")?)?).ok()?,
        operations: operations.collect::<Option<_>>()?,
        rules: Rules::default(),
    };
    if registration.connector_id != member.name {
        return None;
    }
    Some(Loaded {
        r#use,
        document: String::from_utf8(member.content.clone()).ok()?,
        simulator: manifest.get("simulator") != Some(&Json::Bool(false)),
        registration,
    })
}
