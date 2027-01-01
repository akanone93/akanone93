// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Writes the declaration of every operation of a module.

use std::fmt::Write as _;

use kit_contract::{Approval, Caller, Effect};

use crate::access::Access;
use crate::agree::capital;
use crate::document::{Document, Operation};
use crate::fields::{FILE_PART, takes_id};
use crate::image::{Interface, Method};
use crate::library::variant;
use crate::render::{HEAD, Written, snake};

/// The name of the constant of an operation.
pub(crate) fn constant(operation: &str) -> String {
    snake(operation).to_ascii_uppercase()
}

fn approvals(set: &[Approval]) -> String {
    let words: Vec<String> = set
        .iter()
        .map(|word| format!("Approval::{word:?}"))
        .collect();
    format!("&[{}]", words.join(", "))
}

/// The modules that may call: some only if the operation changes nothing.
fn modules(access: &Access, effect: Effect) -> Vec<String> {
    let mut all = access.modules.clone();
    if effect == Effect::Reads {
        all.extend(access.readers.iter().cloned());
    }
    all.sort();
    all.dedup();
    all
}

/// The widening names that a caller of this kind can hold: permissions for staff, rights for a
/// person who may act for somebody else.
fn widening<'a>(one: &Access, widens: &'a [String]) -> Vec<&'a str> {
    let staff = one.caller == Caller::Staff;
    let person = staff || one.caller.is_person();
    let all = widens.iter().map(String::as_str);
    all.filter(|name| person && name.starts_with("wallet.") == staff)
        .collect()
}

fn access(one: &Access, effect: Effect, widens: &[String]) -> String {
    let needs = approvals(&one.needs);
    let modules: Vec<String> = modules(one, effect)
        .iter()
        .map(|name| format!("Module::{}", variant(name)))
        .collect();
    let mut out = if modules.is_empty() {
        format!(
            "Access::new(Caller::{}, {needs})",
            capital(one.caller.word())
        )
    } else {
        format!("Access::modules(&[{}], {needs})", modules.join(", "))
    };
    if !one.connectors.is_empty() {
        out = format!("{out}.connectors(&{:?})", one.connectors);
    }
    if !one.heavier.is_empty() {
        let all: Vec<String> = one
            .heavier
            .iter()
            .map(|(set, when)| {
                let needs = approvals(set);
                format!("Heavier {{ needs: {needs}, when: {when:?} }}")
            })
            .collect();
        out = format!("{out}.heavier(&[{}])", all.join(", "));
    }
    if !one.passes.is_empty() {
        out = format!("{out}.passes(&{:?})", one.passes);
    }
    let widens = widening(one, widens);
    if !widens.is_empty() {
        out = format!("{out}.widening(&{widens:?})");
    }
    out
}

fn operation(
    out: &mut String,
    package: &str,
    interface: &Interface,
    own: &Operation,
    method: &Method,
) -> Written {
    let name = &own.name;
    let all: Vec<String> = own
        .access
        .iter()
        .map(|a| access(a, method.effect, &method.widens))
        .collect();
    let request = format!("{name}Request");
    let request = interface.messages.iter().find(|m| m.name == request);
    let part = request.and_then(|r| r.fields.iter().find(|f| f.kind == FILE_PART));
    let part = part.map_or("", |field| field.name.as_str());
    let takes_id = request.is_some_and(|r| takes_id(&interface.messages, r));
    writeln!(out, "\n/// `{package}.{name}`.\n#[rustfmt::skip]")?;
    writeln!(
        out,
        "pub(super) const {}: Operation = Operation {{",
        constant(name)
    )?;
    writeln!(
        out,
        "    name: \"{name}\",\n    full_name: \"{package}.{name}\","
    )?;
    writeln!(out, "    effect: Effect::{:?},", method.effect)?;
    writeln!(
        out,
        "    access: &[\n        {},\n    ],",
        all.join(",\n        ")
    )?;
    writeln!(out, "    permissions: &{:?},", method.permissions)?;
    writeln!(out, "    feature: {:?},", method.feature)?;
    writeln!(out, "    assurance: Assurance::{:?},", method.assurance)?;
    writeln!(
        out,
        "    steps: &{:?},\n    acts: &{:?},",
        method.steps, method.acts
    )?;
    writeln!(out, "    confirmation: {:?},", method.confirmation)?;
    writeln!(out, "    part: {part:?},\n    takes_id: {takes_id},\n}};")
}

/// The file with all declarations of a module.
/// The declarations of a module that `only` lets through.
pub(crate) fn file(
    document: &Document,
    interface: &Interface,
    only: impl Fn(&Operation) -> bool,
) -> Result<String, std::fmt::Error> {
    let mut body = String::new();
    for method in &interface.methods {
        let own = document.operations.iter().find(|o| o.name == method.name);
        if let Some(own) = own.filter(|own| only(own)) {
            operation(&mut body, &document.package, interface, own, method)?;
        }
    }
    let used =
        |name: &&str| body.contains(&format!("{name}::")) || body.contains(&format!("{name} {{"));
    let all = [
        "Access",
        "Approval",
        "Assurance",
        "Caller",
        "Effect",
        "Heavier",
        "Module",
        "Operation",
    ];
    let names: Vec<&str> = all.into_iter().filter(used).collect();
    let mut out = HEAD.to_owned();
    writeln!(
        out,
        "\n//! The declarations of the operations of `{}`.\n",
        document.module
    )?;
    writeln!(
        out,
        "#[rustfmt::skip]\nuse kit_contract::{{{}}};",
        names.join(", ")
    )?;
    out.push_str(&body);
    Ok(out)
}
