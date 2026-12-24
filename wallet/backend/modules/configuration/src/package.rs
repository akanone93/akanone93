// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The package that carries an active release of `test` into `live` (CFG-050, 051). It is read
//! strictly; the signatures given in `test` cover its documents.

use std::collections::BTreeSet;

use kit_ids::Instant;
use serde_json::{Map, Value, json};

use crate::sealed::Release;
use crate::sign::{
    Activation, Cell, Content, Member, Signature, Subject, Trust, digest_of, effect_named,
    hash_hex, signed_for, signed_in, word,
};
use crate::{base64, json as strict};

/// What a package holds, after its checks.
pub(crate) struct Package {
    pub(crate) members: Vec<(Member, i32)>,
    pub(crate) trials: Vec<(String, String, Vec<u8>)>,
    pub(crate) hash: String,
}

fn bytes(value: &[u8]) -> Option<Value> {
    Some(Value::from(base64::encode(value).ok()?.as_str()))
}

/// Writes the package of a release with its identity and the trial results.
pub(crate) fn write(
    release: &Release,
    id: &str,
    trials: &[(String, String, Vec<u8>)],
    statement: &[Signature],
) -> Option<Vec<u8>> {
    let documents = release
        .members
        .iter()
        .zip(&release.versions)
        .map(|(m, (_, schema))| {
            let content = core::str::from_utf8(&m.content).ok()?;
            Some(
                json!({"kind": m.kind, "name": m.name, "number": m.number, "schema": schema,
                "author": m.author, "content": content}),
            )
        })
        .collect::<Option<Vec<_>>>()?;
    let signatures = written(&release.signatures)?;
    let activation = json!({"number": release.number?,
        "activeAt": release.effective_at?.to_string(), "signatures": written(statement)?});
    let trials = trials
        .iter()
        .map(|(kind, hash, result)| {
            Some(json!({"kind": kind, "hash": hash, "result": bytes(result)?}))
        })
        .collect::<Option<Vec<_>>>()?;
    let mut package = json!({"institution": release.institution, "environment": release.environment,
        "state": "active", "release": id, "preparer": release.preparer,
        "effect": word(release.effect), "notBefore": release.not_before?.to_string(),
        "documents": documents, "signatures": signatures, "trials": trials,
        "activation": activation});
    let seal = hash_hex(strict::canonical(&package).as_bytes());
    package
        .as_object_mut()?
        .insert("seal".to_owned(), seal.into());
    Some(strict::canonical(&package).into_bytes())
}

fn written(signatures: &[Signature]) -> Option<Vec<Value>> {
    signatures
        .iter()
        .map(|s| {
            Some(
                json!({"signer": s.signer, "keyId": s.key_id, "signature": bytes(&s.bytes)?,
                "signedAt": s.signed_at.to_string()}),
            )
        })
        .collect()
}

fn signatures_of(of: &Value) -> Option<Vec<Signature>> {
    of.get("signatures")?
        .as_array()?
        .iter()
        .map(|one| {
            Some(Signature {
                signer: text(one, "signer")?.to_owned(),
                key_id: text(one, "keyId")?.to_owned(),
                bytes: decoded(one, "signature")?,
                signed_at: Instant::parse(text(one, "signedAt")?).ok()?,
            })
        })
        .collect()
}

fn text<'a>(of: &'a Value, name: &str) -> Option<&'a str> {
    of.get(name)?.as_str()
}

fn list<'a>(of: &'a Map<String, Value>, name: &str) -> Option<&'a Vec<Value>> {
    of.get(name)?.as_array()
}

fn decoded(of: &Value, name: &str) -> Option<Vec<u8>> {
    base64::decode(text(of, name)?)
}

/// Reads a package for this institution: whole, unchanged, of an active release of `test`,
/// with two signatures that hold.
pub(crate) fn read(bytes: &[u8], trust: &dyn Trust) -> Option<Package> {
    let mut package = strict::parse(bytes)?;
    let hash = hash_hex(bytes);
    let object = package.as_object_mut()?;
    let seal = object.remove("seal")?;
    if seal.as_str()? != hash_hex(strict::canonical(&package).as_bytes()) {
        return None;
    }
    let object = package.as_object()?;
    let cell = Cell {
        environment: "test".to_owned(),
        ..trust.cell().clone()
    };
    if text(&package, "institution")? != cell.institution
        || text(&package, "environment")? != "test"
        || text(&package, "state")? != "active"
    {
        return None;
    }
    let mut members = Vec::new();
    for document in list(object, "documents")? {
        let member = Member {
            kind: text(document, "kind")?.to_owned(),
            name: text(document, "name")?.to_owned(),
            number: document.get("number")?.as_i64()?,
            content: text(document, "content")?.as_bytes().to_vec(),
            author: text(document, "author")?.to_owned(),
        };
        let schema = i32::try_from(document.get("schema")?.as_i64()?).ok()?;
        members.push((member, schema));
    }
    let signatures = signatures_of(&package)?;
    let signed_members: Vec<Member> = members.iter().map(|(m, _)| m.clone()).collect();
    let content = Content {
        release: text(&package, "release")?.to_owned(),
        digest: digest_of(&signed_members),
        not_before: Instant::parse(text(&package, "notBefore")?).ok()?,
        effect: effect_named(text(&package, "effect")),
    };
    let mut authors: BTreeSet<&str> = signed_members.iter().map(|m| m.author.as_str()).collect();
    authors.insert(text(&package, "preparer")?);
    if members.is_empty() || !signed_in(trust, &cell, &content, &authors, &signatures) {
        return None;
    }
    // That it was active in `test` is signed, not only said (CFG-051).
    let activation = package.get("activation")?;
    let statement = Subject::Activation(Activation {
        release: content.release.clone(),
        digest: content.digest.clone(),
        snapshot: activation.get("number")?.as_i64()?,
        active_at: Instant::parse(text(activation, "activeAt")?).ok()?,
    });
    let signed = signatures_of(activation)?;
    if !signed_for(trust, &cell, &statement, &authors, &signed) {
        return None;
    }
    let mut trials = Vec::new();
    for one in list(object, "trials")? {
        let (kind, hash) = (text(one, "kind")?.to_owned(), text(one, "hash")?.to_owned());
        trials.push((kind, hash, decoded(one, "result")?));
    }
    Some(Package {
        members,
        trials,
        hash,
    })
}
