// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one connector of this program: a signed release of `configuration` in a file, in the
//! form of the answer of `config.WatchSnapshots`, with the signature of the release line
//! beside it. The document of the connector in it is the registration.

use std::path::Path;

use aws_lc_rs::digest::{SHA256, digest};
use configuration::sign::KeyList;
use connectors::{ConnectorUse, OperationKind, OperationSpec, Registration, Rules, Signed};
use kit_program::part::hex;
use serde_json::Value as Json;

use crate::signed;
pub(crate) use crate::signed::{signature, trust};

/// The operations that change nothing; every other one is recorded as an effect.
const READINGS: [&str; 1] = ["GetSimStatus"];

/// A release that two persons and the release line have signed for this cell.
pub(crate) struct Loaded {
    pub(crate) signed: Signed,
    pub(crate) registration: Registration,
    pub(crate) r#use: ConnectorUse,
    /// The signed document, as the program gets it as its configuration.
    pub(crate) document: String,
    /// Whether the manifest calls the program a simulator, or does not say.
    pub(crate) simulator: bool,
}

/// The release in this file; nothing if a signature is missing or foreign, or if the file
/// holds anything that this program cannot serve.
pub(crate) fn load(file: &Path, trust: &KeyList) -> Option<Loaded> {
    let proven = signed::load(file, trust)?;
    registered(Signed {
        content: proven.content,
        signatures: proven.signatures,
        members: proven.members,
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

/// The registration of the one connector of the release.
fn registered(signed: Signed) -> Option<Loaded> {
    let mut found = signed.members.iter().filter(|m| m.kind == "connectors");
    let (Some(member), None) = (found.next(), found.next()) else {
        return None;
    };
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
        signed,
    })
}
