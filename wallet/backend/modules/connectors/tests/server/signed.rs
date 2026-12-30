// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connector document that fits a registration, signed by two persons.

use std::collections::BTreeMap;

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use configuration::sign::{Cell, Content, KeyList, Member, Signature, digest_of};
use connectors::{ConnectorUse, OperationKind, Registration, Signed};
use serde_json::{Value, json};

use crate::world::START;

const SIGNERS: [(&str, u8); 2] = [("stf_2", 12), ("stf_3", 13)];

fn pair(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
}

fn cell() -> Cell {
    Cell {
        id: "cel_01m8qedc00e008000000000001".parse().unwrap(),
        institution: "ins_01".to_owned(),
        environment: "test".to_owned(),
    }
}

pub(crate) fn signers() -> KeyList {
    let keys: BTreeMap<_, _> = SIGNERS
        .iter()
        .map(|(who, seed)| {
            let public = pair(*seed).public_key().as_ref().to_vec();
            (((*who).to_owned(), "k1".to_owned()), public)
        })
        .collect();
    KeyList {
        cell: cell(),
        keys,
        release_line: Vec::new(),
        loosen_wait: core::time::Duration::ZERO,
    }
}

fn operation(spec: &connectors::OperationSpec, file: bool) -> Value {
    let value = spec.kind == OperationKind::Value;
    let amounts: Vec<Value> = spec
        .amounts
        .iter()
        .map(|(c, most)| json!({"currency_code": c, "minor_units": most.to_string()}))
        .collect();
    let message = if value {
        json!({"amount": "a", "currency": "c", "destination": "d", "reference": "r"})
    } else {
        json!({})
    };
    json!({"name": spec.name, "way": if file { "file" } else { "call" }, "value": value,
        "purposes": spec.purposes, "largest_amounts": amounts.clone(),
        "per_minute": {"number": spec.per_minute, "amounts": amounts},
        "not_found_after": format!("{} ms", spec.not_found_after_ms),
        "kept_for": format!("{} ms", spec.kept_for_ms),
        "expected_duration": format!("{} ms", spec.expected_ms),
        "enquiry": spec.enquiry, "messages": [message]})
}

/// The document of §15.1 that covers exactly this registration.
pub(crate) fn document(r: &Registration, r#use: ConnectorUse) -> Value {
    let rules = &r.rules;
    let build = r.build_id.map(|b| format!("{b:02x}")).concat();
    let operations: Vec<Value> = r
        .operations
        .iter()
        .map(|o| operation(o, rules.outgoing.contains(&o.name)))
        .collect();
    let callbacks: Vec<Value> = rules
        .callbacks
        .iter()
        .map(|c| json!({"name": c.name, "way": "address"}))
        .collect();
    let files: Vec<Value> = rules
        .files
        .iter()
        .map(|f| json!({"kind": f.kind, "direction": "in"}))
        .collect();
    let known: Vec<Value> = rules
        .translations
        .iter()
        .map(|t| json!({"operation": "SendPayment", "code": t.code}))
        .collect();
    let types: Vec<Value> = r
        .types
        .iter()
        .enumerate()
        .map(|(n, kind)| {
            if n == 0 {
                json!({"type": kind, "operations": operations, "callbacks": callbacks,
                    "files": files, "known_codes": known})
            } else {
                json!({"type": kind})
            }
        })
        .collect();
    let days: Vec<Value> = rules
        .files
        .iter()
        .map(|f| {
            json!({"kind": f.kind, "reference": true,
                "days": if f.business_days { "business" } else { "every" }})
        })
        .collect();
    let translations: Vec<Value> = rules
        .translations
        .iter()
        .map(|t| json!({"code": t.code, "reason": t.reason, "text_key": t.text_key}))
        .collect();
    json!({
        "connector_id": r.connector_id, "types": r.types, "use": r#use.code(),
        "program": r.program, "gate": r.gate, "version": r.version, "build_id": build,
        "manifest": {
            "name": "iso20022-online", "version": r.version, "build_id": build,
            "contract_version": "1.0", "simulator": false,
            "settings_schema": {"type": "object", "properties": {
                "mapping": {"type": "string"},
                "participant": {"type": "string", "x-environment": true}}},
            "addresses": [{"name": "network", "host": "network.example.org", "port": 443,
                "transport": "https", "private": false}],
            "credentials": [{"name": "client", "format": "client_certificate"}],
            "types": types,
        },
        "settings": {"mapping": "1", "participant": "test"},
        "callback_sender": {"method": "hmac_sha256", "key": "k", "signed_parts":
            ["body", "time"], "addresses": rules.sender_addresses},
        "files": days, "translations": translations, "hours": rules.hours,
        "supplier": {"name": "Example Network", "function": "payments to other banks",
            "data_classes": ["account_number", "name"], "places": ["XX"], "subcontractors": [],
            "service_stops": true,
            "leaving": {"plan": "The second connector takes over.", "tested_on": "2026-06-01"}},
    })
}

/// A release of one document as two persons sign it; the registration gets its digest.
pub(crate) fn release(documents: &[(&str, &Value)]) -> Signed {
    release_at(documents, START - 1000)
}

pub(crate) fn release_at(documents: &[(&str, &Value)], at: i64) -> Signed {
    let members: Vec<Member> = documents
        .iter()
        .map(|(name, document)| Member {
            kind: "connectors".to_owned(),
            name: (*name).to_owned(),
            number: 1,
            content: configuration::json::canonical(document).into_bytes(),
            author: "stf_1".to_owned(),
        })
        .collect();
    let at = kit_ids::Instant::from_unix_millis(at).unwrap();
    let content = Content {
        release: "cfg_01m8qedc00e008000000000001".to_owned(),
        digest: digest_of(&members),
        not_before: at,
        effect: configuration::ConfigEffect::Loosens,
    };
    let signatures = SIGNERS
        .iter()
        .map(|(who, seed)| Signature {
            signer: (*who).to_owned(),
            key_id: "k1".to_owned(),
            bytes: pair(*seed)
                .sign(&content.message(&cell(), who, at))
                .as_ref()
                .to_vec(),
            signed_at: at,
        })
        .collect();
    Signed {
        content,
        signatures,
        members,
    }
}

pub(crate) fn digest_in(signed: &Signed, connector: &str) -> [u8; 32] {
    let member = signed.members.iter().find(|m| m.name == connector).unwrap();
    digest(&SHA256, &member.content)
        .as_ref()
        .try_into()
        .unwrap()
}
