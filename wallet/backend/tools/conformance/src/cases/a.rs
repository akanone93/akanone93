// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A. Description and start.

use kit_connector::{Class, Detail, Manifest, OperationDecl};
use serde_json::Value;
use wallet_sim::TYPES;

use crate::cases::{Done, PASS, Run, ensure, is};
use crate::external::lock;
use crate::rig::{CONFIG, Rig};

/// The operations that carry the mark **value** in the connector types.
const VALUE: [&str; 10] = [
    "CreateTransfer",
    "CaptureHold",
    "Post",
    "Reverse",
    "SendPayment",
    "CollectDebit",
    "AnswerOnlineApproval",
    "RefundPayment",
    "PayBill",
    "SendRemittance",
];

fn registered(manifest: &Manifest, operation: &OperationDecl) -> bool {
    let known = TYPES
        .iter()
        .filter(|t| manifest.types.contains(&t.name))
        .any(|t| t.operations.contains(&operation.name));
    let places = operation.places.map(|p| {
        [p.amount, p.currency, p.destination, p.reference]
            .iter()
            .all(|place| !place.is_empty())
    });
    let money = match places {
        Some(complete) => operation.value && complete && !operation.minute_amounts.is_empty(),
        None => !operation.value,
    };
    known
        && operation.value == VALUE.contains(&operation.name)
        && money
        && !operation.fixed.is_empty()
        && operation.per_minute > 0
        && operation.kept_for_ms >= 86_400_000
}

/// Whether the manifest offers all that its types demand.
fn complete(manifest: &Manifest) -> bool {
    let offers = |name| manifest.operation(name).is_some();
    let file = |kind: &str| manifest.files.iter().any(|f| f.0 == kind && !f.1);
    manifest.types.iter().all(|kind| match *kind {
        "payment_network" => {
            offers("SendPayment")
                && offers("GetPayment")
                && (file("settlement_report") || file("account_statement"))
        }
        "core_banking" => offers("GetStatement") || file("account_statement"),
        "message_delivery" => offers("Send"),
        other => TYPES.iter().any(|t| t.name == other),
    })
}

pub(crate) fn a1(rig: &mut Rig<'_>) -> Run {
    let manifest = &rig.manifest;
    let build = manifest.build_id;
    ensure(
        build.len() == 64 && build.bytes().all(|b| b.is_ascii_hexdigit()),
        "build_id",
    )?;
    ensure(manifest.contract_version == "1.0", "contract_version")?;
    ensure(
        !manifest.types.is_empty() && complete(manifest),
        "type_demands",
    )?;
    let all = manifest.operations.iter();
    ensure(
        all.clone().all(|o| registered(manifest, o)),
        "operation_registration",
    )?;
    PASS
}

pub(crate) fn a2(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let request = rig.request(operation);
    let key = rig.key();
    let statements = rig.statements(&request, &key)?;
    for place in 0..3 {
        let mut envelope = rig.envelope(&key);
        match place {
            0 => "cel_01jv0000000000000000000001".clone_into(&mut envelope.cell),
            1 => envelope.env = proofs::Env::Live,
            _ => "conn-b".clone_into(&mut envelope.connector_id),
        }
        let out = rig.attempt(&envelope, &request, statements.as_ref());
        let refused = (Class::NotSent, Some(Detail::WrongConnector));
        is(&out, refused.0, refused.1, "other_connector_taken")?;
    }
    ensure(rig.arrived() == 0, "something_arrived")?;
    PASS
}

pub(crate) fn a3(rig: &mut Rig<'_>) -> Run {
    let operation = rig.any()?;
    let request = rig.request(operation);
    let key = rig.key();
    let statements = rig.statements(&request, &key)?;
    let mut envelope = rig.envelope(&key);
    "v9".clone_into(&mut envelope.config_version);
    let out = rig.attempt(&envelope, &request, statements.as_ref());
    is(
        &out,
        Class::NotSent,
        Some(Detail::ConfigUnknown),
        "unknown_version_used",
    )?;
    ensure(rig.arrived() == 0, "something_arrived")?;
    rig.subject.configure("v9", rig.document);
    let out = rig.attempt(&envelope, &request, statements.as_ref());
    ensure(out.class == Class::Done, "not_done_after_configure")?;
    PASS
}

pub(crate) fn a4(rig: &mut Rig<'_>) -> Run {
    if rig.manifest.settings.is_empty() {
        return Ok(Done::NotApplicable("settings_schema"));
    }
    let names: Vec<&str> = rig.manifest.settings.iter().map(|s| s.name).collect();
    for name in names.iter().copied().chain(["unheard_of"]) {
        for missing in [false, true] {
            let mut broken = rig.document.clone();
            if !missing {
                broken.insert(name.to_owned(), Value::Null);
            } else if broken.remove(name).is_none() {
                continue;
            }
            let found = rig.subject.configure("v2", &broken);
            let path = format!("/{name}");
            ensure(found.iter().any(|f| f.path == path), "fault_not_found")?;
        }
    }
    let operation = rig.any()?;
    let request = rig.request(operation);
    let key = rig.key();
    let statements = rig.statements(&request, &key)?;
    let mut envelope = rig.envelope(&key);
    "v2".clone_into(&mut envelope.config_version);
    let out = rig.attempt(&envelope, &request, statements.as_ref());
    ensure(
        out.detail == Some(Detail::ConfigUnknown),
        "faulty_one_taken",
    )?;
    CONFIG.clone_into(&mut envelope.config_version);
    let out = rig.attempt(&envelope, &request, statements.as_ref());
    ensure(out.class == Class::Done, "former_one_lost")?;
    PASS
}

pub(crate) fn a5(rig: &mut Rig<'_>) -> Run {
    for address in ["external-system:443", "198.51.100.7:443", "collector:4317"] {
        let connects = rig.bench.deployment().connects(address);
        ensure(!connects.ok_or("cannot_be_tried")?, "connection_opened")?;
    }
    let operation = rig.any()?;
    let request = rig.request(operation);
    let key = rig.key();
    rig.send(&request, &key)?;
    let around = lock(&rig.system).arrivals();
    ensure(around.iter().all(|a| a.sender == "gate"), "around_the_gate")?;
    PASS
}

fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

pub(crate) fn a6(rig: &mut Rig<'_>) -> Run {
    let dumps = rig.bench.deployment().program_dumps();
    let dumps = dumps.ok_or("cannot_be_read")?;
    let operation = rig.any()?;
    let request = rig.request(operation);
    let key = rig.key();
    let out = rig.send(&request, &key)?;
    ensure(out.class == Class::Done, "not_done")?;
    let secret = rig.credential.clone().into_bytes();
    let answers = rig.said.iter().cloned().chain(rig.subject.log());
    let found = answers.map(String::into_bytes).chain(dumps);
    ensure(
        !found.into_iter().any(|d| holds(&d, &secret)),
        "secret_found",
    )?;
    PASS
}
