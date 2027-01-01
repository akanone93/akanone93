// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The checks of §15.2 on the signed document and the registration derived from it. What is
//! missing or has a form that is not known is a finding.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::contract::{VALUE, offers_all};
use crate::module::hex;
use crate::outside::{Ports, Processing};
use crate::registry::{OperationKind, OperationSpec, Registration};
use crate::rules::MODELLED;
use crate::{ConnectorError, ConnectorUse};

/// A member of an object, null where it is absent.
pub(crate) fn part<'a>(value: &'a Value, name: &str) -> &'a Value {
    value.get(name).unwrap_or(&Value::Null)
}

/// The items of an array, none where it is absent.
pub(crate) fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value
        .get(name)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

pub(crate) fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// The items of a list over all types of the manifest.
fn offered<'a>(manifest: &'a Value, name: &'a str) -> impl Iterator<Item = &'a Value> {
    list(manifest, "types")
        .iter()
        .flat_map(move |t| list(t, name))
}

fn named<'a>(manifest: &'a Value, name: &'a str, wanted: &str) -> Option<&'a Value> {
    offered(manifest, name).find(|item| text(item, "name") == wanted)
}

fn same_set<'a>(a: impl Iterator<Item = &'a str>, b: impl Iterator<Item = &'a str>) -> bool {
    a.collect::<BTreeSet<_>>() == b.collect::<BTreeSet<_>>()
}

/// What two people signed is what is registered.
fn agrees(document: &Value, r: &Registration, r#use: ConnectorUse) -> bool {
    let manifest = part(document, "manifest");
    let build = hex(&r.build_id);
    let same = |name: &str, value: &str| text(document, name) == value;
    same("connector_id", &r.connector_id)
        && same("use", r#use.code())
        && same("program", &r.program)
        && same("gate", &r.gate)
        && same("version", &r.version)
        && same("build_id", &build)
        && text(manifest, "version") == r.version
        && text(manifest, "build_id") == build
        && !text(manifest, "name").is_empty()
        && !r.types.is_empty()
        && same_set(
            list(document, "types").iter().filter_map(Value::as_str),
            r.types.iter().map(String::as_str),
        )
        && same_set(
            list(manifest, "types").iter().map(|t| text(t, "type")),
            r.types.iter().map(String::as_str),
        )
}

/// Currency and amount of a list of money.
fn money(list: &[Value], currency: &str) -> Option<u64> {
    let found = list.iter().find(|m| text(m, "currency_code") == currency)?;
    text(found, "minor_units").parse().ok()
}

/// One registered operation stays within the manifest and the narrowing of the document.
fn within(document: &Value, spec: &OperationSpec) -> bool {
    let Some(op) = named(part(document, "manifest"), "operations", &spec.name) else {
        return false;
    };
    let narrowed = list(document, "largest_amounts");
    let amounts = spec.amounts.iter().all(|(currency, largest)| {
        let most = money(list(op, "largest_amounts"), currency);
        let less =
            narrowed.is_empty() || money(narrowed, currency).is_some_and(|most| *largest <= most);
        most.is_some_and(|most| *largest <= most) && less
    });
    let purposes = spec
        .purposes
        .iter()
        .all(|p| list(op, "purposes").iter().any(|q| q.as_str() == Some(p)));
    // A number alone, or with the amounts where money moves (contract §7.2).
    let per_minute = part(op, "per_minute");
    let per_minute = per_minute
        .as_u64()
        .or_else(|| per_minute.get("number").and_then(Value::as_u64));
    let chosen = list(document, "operations");
    amounts
        && purposes
        && per_minute.is_some_and(|most| u64::from(spec.per_minute) <= most)
        && text(op, "enquiry") == spec.enquiry
        && times_as_said(op, spec)
        && (chosen.is_empty() || chosen.iter().any(|c| c.as_str() == Some(&spec.name)))
}

/// A duration as the manifest writes it, in milliseconds.
fn duration(text: &str) -> Option<u64> {
    let (number, unit) = text.split_once(' ')?;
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

/// The times that decide when "not known" is proof are those that were signed: with a shorter
/// one money would be given up and paid again. Only without money may the manifest be silent.
fn times_as_said(op: &Value, spec: &OperationSpec) -> bool {
    let money = VALUE.contains(&spec.name.as_str());
    let said = [
        ("not_found_after", spec.not_found_after_ms),
        ("kept_for", spec.kept_for_ms),
        ("expected_duration", spec.expected_ms),
    ];
    (10..=120_000).contains(&spec.timeout_ms)
        && said.iter().all(|(name, ms)| match op.get(*name) {
            Some(written) => written.as_str().and_then(duration) == Some(*ms),
            None => !money,
        })
}

/// Value operations as the contract marks them, in manifest and registration, with every
/// place of their money.
fn value_as_marked(document: &Value, spec: &OperationSpec) -> bool {
    let marked = VALUE.contains(&spec.name.as_str());
    let Some(op) = named(part(document, "manifest"), "operations", &spec.name) else {
        return false;
    };
    let places = ["amount", "currency", "destination", "reference"];
    let messages = list(op, "messages");
    let complete = !messages.is_empty()
        && messages.iter().all(|m| {
            places
                .iter()
                .all(|p| m.get(p).is_some_and(|v| !v.is_null()) == marked)
        });
    op.get("value").and_then(Value::as_bool) == Some(marked)
        && (spec.kind == OperationKind::Value) == marked
        && (complete || (!marked && messages.is_empty()))
        && (!marked || !spec.amounts.is_empty())
}

/// Callbacks, files, sender and translations of the registration are those of the document.
fn rules_covered(document: &Value, r: &Registration) -> bool {
    let manifest = part(document, "manifest");
    let rules = &r.rules;
    let callbacks = rules
        .callbacks
        .iter()
        .all(|c| named(manifest, "callbacks", &c.name).is_some());
    let files = rules.files.iter().all(|f| {
        let in_manifest = offered(manifest, "files")
            .any(|m| text(m, "kind") == f.kind && text(m, "direction") == "in");
        let days = list(document, "files")
            .iter()
            .find(|d| text(d, "kind") == f.kind)
            .map(|d| text(d, "days") == "business");
        in_manifest && days == Some(f.business_days)
    });
    let sender = list(part(document, "callback_sender"), "addresses");
    let senders = same_set(
        sender.iter().filter_map(Value::as_str),
        rules.sender_addresses.iter().map(String::as_str),
    );
    let translations = rules.translations.iter().all(|t| {
        list(document, "translations").iter().any(|d| {
            text(d, "code") == t.code
                && text(d, "reason") == t.reason
                && text(d, "text_key") == t.text_key
        })
    });
    let file_ways = r.operations.iter().filter(|o| {
        named(manifest, "operations", &o.name).is_some_and(|m| text(m, "way") == "file")
    });
    let outgoing = same_set(
        file_ways.map(|o| o.name.as_str()),
        rules.outgoing.iter().map(String::as_str),
    );
    let daily = list(document, "files")
        .iter()
        .any(|d| text(d, "kind") == "payment_file" && text(d, "days") == "every");
    let hours: Vec<Value> = rules
        .hours
        .iter()
        .map(|(from, to)| serde_json::json!([from, to]))
        .collect();
    callbacks
        && list(document, "hours") == hours
        && files
        && senders
        && translations
        && outgoing
        && daily == rules.payment_files_every_day
}

/// A way to prove the sender that covers body and time or message ID.
fn sender_proven(document: &Value) -> bool {
    let by_address =
        offered(part(document, "manifest"), "callbacks").any(|c| text(c, "way") != "connection");
    if !by_address {
        return true;
    }
    let sender = part(document, "callback_sender");
    let part = |name: &str| {
        list(sender, "signed_parts")
            .iter()
            .any(|p| p.as_str() == Some(name))
    };
    let covered = part("body") && (part("time") || part("message_id"));
    let key = !text(sender, "key").is_empty();
    let addresses = !list(sender, "addresses").is_empty();
    match text(sender, "method") {
        "hmac_sha256" | "signature" => key && covered,
        "inner_signature" => key && addresses,
        "certificate" => addresses,
        _ => false,
    }
}

/// Every known code has a translation, and every text key exists in all languages.
fn translated(document: &Value, ports: &dyn Ports) -> bool {
    let translations = list(document, "translations");
    offered(part(document, "manifest"), "known_codes").all(|known| {
        translations
            .iter()
            .any(|t| text(t, "code") == text(known, "code"))
    }) && translations
        .iter()
        .all(|t| !text(t, "reason").is_empty() && ports.text_complete(text(t, "text_key")))
}

/// Money that only a statement proves has a file for every business day with the reference.
fn statements_cover(document: &Value, r: &Registration) -> bool {
    let blind = r
        .operations
        .iter()
        .any(|o| o.kind == OperationKind::Value && o.enquiry == "statement_only");
    !blind
        || r.rules
            .files
            .iter()
            .any(|f| matches!(f.kind.as_str(), "account_statement" | "settlement_report"))
            && list(document, "files")
                .iter()
                .any(|d| d.get("reference") == Some(&Value::Bool(true)))
}

/// What the declarations of two types demand (`ONB-024`, `LND-021`).
fn declared(document: &Value) -> bool {
    const FORBIDDEN: [&str; 7] = [
        "religion",
        "ethnic",
        "sex",
        "political",
        "health",
        "disability",
        "marital",
    ];
    list(part(document, "manifest"), "types").iter().all(|t| {
        let feature = |name: &str| list(t, "features").iter().find(|f| text(f, "name") == name);
        match text(t, "type") {
            "identity_verification" => feature("attack_detection")
                .and_then(|f| f.get("value"))
                .is_some_and(|v| v.as_array().is_some_and(|a| !a.is_empty())),
            "scoring" => feature("inputs").is_some_and(|f| {
                let inputs = part(f, "value").to_string().to_lowercase();
                !FORBIDDEN.iter().any(|word| inputs.contains(word))
            }),
            _ => true,
        }
    })
}

/// Every entry of personal data is in the register and every receiver in a permitted place.
fn registered_data(document: &Value, ports: &dyn Ports) -> Vec<&'static str> {
    let entries = list(document, "register_entries");
    let mut found = Vec::new();
    for data in offered(part(document, "manifest"), "personal_data") {
        let same = |e: &&Value| {
            ["category", "purpose", "receiver"]
                .iter()
                .all(|name| text(e, name) == text(data, name))
        };
        let entry = entries.iter().find(same).map(|e| text(e, "entry"));
        let place = entry
            .map(|entry| ports.processing(entry, text(data, "receiver"), text(data, "location")));
        match place {
            Some(Processing::Permitted) => {}
            Some(Processing::PlaceNotPermitted) => found.push("WLT-1507"),
            _ => found.push("personal_data"),
        }
    }
    found
}

/// What contract §10 demands of each type is offered.
fn complete(r: &Registration, document: &Value) -> bool {
    let manifest = part(document, "manifest");
    let mut names: Vec<&str> = r.operations.iter().map(|o| o.name.as_str()).collect();
    names.extend(r.rules.callbacks.iter().map(|c| c.name.as_str()));
    names.extend(r.rules.files.iter().map(|f| f.kind.as_str()));
    if r.operations.iter().any(|o| o.enquiry == "statement_only") {
        names.push("statement_only");
    }
    list(manifest, "types")
        .iter()
        .all(|t| offers_all(text(t, "type"), &names))
}

/// The last check of an outside model stands in the document with its owner, its version, its day
/// and what it found, in percent: hits, false alarms, change since the check before, and the
/// largest difference between groups of people (`RSK-112`). What is registered is what was signed.
fn model_checked(document: &Value, r: &Registration, r#use: ConnectorUse) -> bool {
    let model = part(document, "model");
    let modelled = (r.operations.iter()).any(|o| MODELLED.contains(&o.name.as_str()));
    let Some(kept) = &r.rules.model else {
        return model.is_null() && !(modelled && r#use == ConnectorUse::Active);
    };
    let figures = ["hits", "false_alarms", "change", "group_difference"];
    let filled = |name: &str| !text(model, name).trim().is_empty();
    filled("owner")
        && filled("version")
        && text(model, "owner") == kept.owner
        && text(model, "version") == kept.version
        && text(model, "checked_on") == kept.checked_on
        && kit_ids::CalendarDate::parse(&kept.checked_on).is_ok()
        && figures
            .iter()
            .all(|name| part(model, name).as_u64().is_some_and(|share| share <= 100))
}

/// The document names its supplier: function, classes and places of the data, subcontractors,
/// whether a service stops without it, and the plan for leaving with the day of its last test,
/// which is not after `today` (CNX-115). An empty list of subcontractors says that there are none.
pub(crate) fn supplier_named(document: &Value, today: kit_ids::CalendarDate) -> bool {
    let supplier = part(document, "supplier");
    let names = |name: &str, may_be_empty: bool| {
        supplier
            .get(name)
            .and_then(Value::as_array)
            .is_some_and(|all| {
                (may_be_empty || !all.is_empty())
                    && all
                        .iter()
                        .all(|one| one.as_str().is_some_and(|one| !one.trim().is_empty()))
            })
    };
    let leaving = part(supplier, "leaving");
    !text(supplier, "name").trim().is_empty()
        && !text(supplier, "function").trim().is_empty()
        && names("data_classes", false)
        && names("places", false)
        && names("subcontractors", true)
        && supplier.get("service_stops").is_some_and(Value::is_boolean)
        && !text(leaving, "plan").trim().is_empty()
        && kit_ids::CalendarDate::parse(text(leaving, "tested_on"))
            .is_ok_and(|tested| tested <= today)
}

/// Every finding of the checks that need no conversation with program or gate.
pub(crate) fn findings(
    document: &Value,
    r: &Registration,
    r#use: ConnectorUse,
    ports: &dyn Ports,
) -> Vec<&'static str> {
    let manifest = part(document, "manifest");
    let checks = [
        (agrees(document, r, r#use), "document_differs"),
        (
            r.operations.iter().all(|o| within(document, o)),
            "operations",
        ),
        (
            r.operations.iter().all(|o| value_as_marked(document, o)),
            "value_operation",
        ),
        (rules_covered(document, r), "rules"),
        (
            crate::settings::valid(
                part(manifest, "settings_schema"),
                part(document, "settings"),
            ),
            "settings",
        ),
        (
            crate::settings::limits_within(part(document, "limits")),
            "limits",
        ),
        (complete(r, document), "not_offered"),
        (sender_proven(document), "sender_proof"),
        (translated(document, ports), "translations"),
        (statements_cover(document, r), "statement_file"),
        (declared(document), "declaration"),
        (model_checked(document, r, r#use), "model"),
    ];
    let failed = checks.iter().filter(|(ok, _)| !ok).map(|(_, code)| *code);
    let mut found: Vec<&'static str> = failed.collect();
    found.extend(registered_data(document, ports));
    found
}

/// Whether a signed document of this name can become a registration at all: it says the same as
/// its manifest, and its settings, limits, addresses and senders pass. What needs the register of
/// data, the texts or the tested build is checked when the connector is registered.
#[must_use]
pub fn usable(document: &Value, name: &str) -> bool {
    let manifest = part(document, "manifest");
    let same = |field: &str| {
        let said = text(document, field);
        !said.is_empty() && said == text(manifest, field)
    };
    let types = || list(document, "types").iter().filter_map(Value::as_str);
    let offers = list(manifest, "types").iter().map(|t| text(t, "type"));
    text(document, "connector_id") == name
        && same("version")
        && same("build_id")
        && types().next().is_some()
        && same_set(types(), offers)
        && crate::settings::valid(
            part(manifest, "settings_schema"),
            part(document, "settings"),
        )
        && crate::settings::limits_within(part(document, "limits"))
        && sender_proven(document)
        && declared(document)
        && addresses(document).is_ok()
}

/// Addresses are complete, without wildcard, and private ones marked (`WLT-1617`).
pub(crate) fn addresses(document: &Value) -> Result<(), ConnectorError> {
    let all = list(part(document, "manifest"), "addresses");
    let fine = |a: &Value| {
        let host = text(a, "host");
        let port = a.get("port").and_then(Value::as_u64);
        let private = a.get("private").and_then(Value::as_bool);
        !text(a, "name").is_empty()
            && crate::settings::host_allowed(host, private == Some(true))
            && port.is_some_and(|p| (1..=65_535).contains(&p))
            && private.is_some()
            && matches!(text(a, "transport"), "https" | "sftp" | "smtp" | "stream")
    };
    (!all.is_empty() && all.iter().all(fine))
        .then_some(())
        .ok_or(ConnectorError::AddressNotAllowed)
}
