// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Compares the document of a module with its `.proto` file and its samples.

use std::collections::BTreeSet;
use std::path::Path;

use kit_contract::{Approval, Caller};

use crate::document::{Document, Grant, Operation};
use crate::image::{Interface, Method};
use crate::output::names;

/// `ledger` as `Ledger`; the first letter of an event likewise.
pub(crate) fn capital(word: &str) -> String {
    let mut letters = word.chars();
    let first = letters.next().map(|l| l.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

/// Names on one side only, each as a finding.
fn differences(what: &str, document: &BTreeSet<String>, proto: &BTreeSet<String>) -> Vec<String> {
    let missing = document.difference(proto);
    let surplus = proto.difference(document);
    missing
        .map(|name| format!("{what} {name} is missing in the .proto file"))
        .chain(surplus.map(|name| format!("{what} {name} is not in the document")))
        .collect()
}

/// A declared permission or right must be one that opens the operation in the document.
fn opened(what: &str, declared: &str, grants: &[Grant], operation: &str) -> Option<String> {
    let opens = |grant: &&Grant| grant.operations.iter().any(|name| name == operation);
    let names: Vec<&str> = grants
        .iter()
        .filter(opens)
        .map(|g| g.name.as_str())
        .collect();
    let fits = if names.is_empty() {
        declared.is_empty()
    } else {
        names.contains(&declared)
    };
    (!fits).then(|| format!("{operation}: {what} \"{declared}\" instead of {names:?}"))
}

fn method(document: &Document, operation: &Operation, method: &Method) -> Vec<String> {
    let name = format!("{}.{}", document.package, operation.name);
    let mut found = Vec::new();
    found.extend(opened(
        "permission",
        &method.permission,
        &document.permissions,
        &name,
    ));
    found.extend(opened("right", &method.right, &document.rights, &name));
    let needs = |word| operation.access.iter().any(|a| a.needs.contains(&word));
    let signed =
        needs(Approval::Approve) || needs(Approval::ApprovePlus) || needs(Approval::FourEyes);
    if signed != method.approval {
        found.push(format!(
            "{name}: the declared approval differs from the document"
        ));
    }
    if signed && method.steps.is_empty() {
        found.push(format!("{name}: what is approved needs its steps"));
    }
    let word = |step: &String| step.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    if !method.steps.iter().all(word) {
        found.push(format!("{name}: a step is written in lower snake_case"));
    }
    let by_staff = operation.access.iter().any(|a| a.caller == Caller::Staff);
    if by_staff && method.permission.is_empty() {
        found.push(format!("{name}: staff call it, but no permission opens it"));
    }
    found
}

/// Refuses every difference between document, `.proto` file and samples.
pub(crate) fn check(root: &Path, document: &Document, interface: &Interface) -> Result<(), String> {
    let package = capital(&document.package);
    let mut found = Vec::new();
    if interface.service != format!("{package}Service") {
        found.push(format!("the service must be {package}Service"));
    }
    let written = document.operations.iter().map(|o| o.name.clone()).collect();
    let declared = interface.methods.iter().map(|m| m.name.clone()).collect();
    found.extend(differences("operation", &written, &declared));
    for operation in &document.operations {
        let own = interface.methods.iter().find(|m| m.name == operation.name);
        found.extend(own.into_iter().flat_map(|m| method(document, operation, m)));
    }
    let event = |name: &String| format!("{package}{}", capital(name));
    let written = document.events.iter().map(event).collect();
    let declared = interface.events.iter().map(|e| e.name.clone()).collect();
    found.extend(differences("event", &written, &declared));
    let folder = format!("registers/samples/{}", document.module);
    let samples: BTreeSet<String> = names(&root.join(&folder)).into_iter().collect();
    let wanted: BTreeSet<String> = document
        .events
        .iter()
        .map(|e| format!("{e}.json"))
        .collect();
    for name in wanted.symmetric_difference(&samples) {
        found.push(format!(
            "{folder}/{name}: one sample for each event, no other file"
        ));
    }
    if found.is_empty() {
        return Ok(());
    }
    Err(format!("{}:\n  {}", document.module, found.join("\n  ")))
}

#[cfg(test)]
#[path = "agree_tests.rs"]
mod tests;
