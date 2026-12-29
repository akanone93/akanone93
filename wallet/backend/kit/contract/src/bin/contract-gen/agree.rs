// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Compares the document of a module with its `.proto` file and its samples.

use std::collections::BTreeSet;
use std::path::Path;

use kit_contract::{Approval, Caller, Effect};

use crate::access::Access;
use crate::content;
use crate::document::{Document, Operation};
use crate::fields::{CONFIRMATION, Message};
use crate::image::{Interface, Method, Signed};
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

/// The permissions and rights that open an operation in the document must all be declared, and
/// no other.
fn opened(document: &Document, declared: &[String], operation: &str) -> Option<String> {
    let grants = document.permissions.iter().chain(&document.rights);
    let opens = grants.filter(|grant| grant.operations.iter().any(|name| name == operation));
    let wanted: BTreeSet<&str> = opens.map(|grant| grant.name.as_str()).collect();
    let given: BTreeSet<&str> = declared.iter().map(String::as_str).collect();
    (wanted != given || given.len() != declared.len())
        .then(|| format!("{operation}: permission {given:?} instead of {wanted:?}"))
}

/// A permission or right that only widens: one of the module's table that does not also admit,
/// each once, and some caller of the operation can hold it.
fn widened(document: &Document, operation: &Operation, method: &Method) -> Option<String> {
    let grants = document.permissions.iter().chain(&document.rights);
    let known: BTreeSet<&str> = grants.map(|grant| grant.name.as_str()).collect();
    let mut seen = BTreeSet::new();
    let fits = |name: &String| {
        let of_staff = name.starts_with("wallet.");
        operation.access.iter().any(|a| {
            (a.caller == Caller::Staff) == of_staff
                && (of_staff || a.caller.is_person())
                && a.caller != Caller::Public
        })
    };
    let wrong = method.widens.iter().find(|name| {
        !known.contains(name.as_str())
            || method.permissions.contains(name)
            || !seen.insert(name.as_str())
            || !fits(name)
    });
    wrong.map(|name| format!("{}: {name} cannot widen the answer", operation.name))
}

/// Whether a person or a second person has to confirm this.
fn is_signed(set: &[Approval]) -> bool {
    let words = [Approval::Approve, Approval::ApprovePlus, Approval::FourEyes];
    set.iter().any(|word| words.contains(word))
}

/// Whether a person outside the staff confirms the content, always or by content.
fn is_approved(access: &Access) -> bool {
    let words =
        |set: &[Approval]| set.contains(&Approval::Approve) || set.contains(&Approval::ApprovePlus);
    words(&access.needs) || access.heavier.iter().any(|(set, _)| words(set))
}

fn signature(operation: &Operation) -> Signed {
    if operation.access.iter().any(|a| !a.heavier.is_empty()) {
        Signed::ByContent
    } else if operation.access.iter().any(|a| is_signed(&a.needs)) {
        Signed::Required
    } else {
        Signed::None
    }
}

/// A confirmation that is handed on: only where nobody but modules calls, and in the request.
fn handed_on(operation: &Operation, method: &Method, request: Option<&Message>) -> Option<String> {
    let mut access = operation.access.iter();
    let hands_on = access.any(|a| a.caller == Caller::System && is_approved(a));
    let field = &method.confirmation;
    if !hands_on {
        let fault = "only an operation that modules alone call, and that a person approves, \
                     names a confirmation";
        return (!field.is_empty()).then(|| fault.to_owned());
    }
    let mut fields = request.into_iter().flat_map(|request| &request.fields);
    let is_there = fields.any(|f| f.name == *field && f.kind == CONFIRMATION);
    let fault = "the declaration needs the field of the request with the confirmation of the \
                 person, which has the type Confirmation";
    (!is_there).then(|| fault.to_owned())
}

/// The steps of an operation against its effect.
fn steps(method: &Method) -> Option<&'static str> {
    let word = |step: &String| {
        let mut bytes = step.bytes();
        !step.is_empty() && bytes.all(|b| b.is_ascii_lowercase() || b == b'_')
    };
    match (method.effect, method.steps.is_empty()) {
        (Effect::Reads, false) => Some("an operation that reads has no steps"),
        (Effect::Writes | Effect::Acts, true) => Some("what changes something needs its steps"),
        _ if !method.steps.iter().all(word) => Some("a step is written in lower snake_case"),
        _ => None,
    }
}

fn method(
    document: &Document,
    operation: &Operation,
    method: &Method,
    request: Option<&Message>,
) -> Vec<String> {
    let name = format!("{}.{}", document.package, operation.name);
    let mut found = Vec::new();
    found.extend(opened(document, &method.permissions, &name));
    found.extend(widened(document, operation, method));
    let mut find = |fault: &str| found.push(format!("{name}: {fault}"));
    let wanted = signature(operation);
    if wanted != method.approval {
        let given = method.approval;
        find(&format!("the approval is {given:?} instead of {wanted:?}"));
    }
    if let Some(fault) = steps(method) {
        find(fault);
    }
    match (
        operation.access.iter().any(is_approved),
        method.acts.is_empty(),
    ) {
        (true, true) => find("a person approves it, so it needs its act"),
        (false, false) => find("no person approves it, so it has no act"),
        _ => {}
    }
    if let Some(fault) = handed_on(operation, method, request) {
        find(&fault);
    }
    // With nothing but `session`, the row for every person signed in has named the operation.
    let by_staff = operation
        .access
        .iter()
        .any(|a| a.caller == Caller::Staff && a.needs != [Approval::Session]);
    let of_staff = |name: &String| name.starts_with("wallet.");
    if by_staff && !method.permissions.iter().any(of_staff) {
        find("staff call it, but no permission opens it");
    }
    found
}

/// Whether every event has its message with the content of the document, and its sample.
fn events(root: &Path, document: &Document, interface: &Interface) -> Vec<String> {
    let package = capital(&document.package);
    let written = || document.events.iter().flat_map(|event| &event.names);
    let message = |name: &String| format!("{package}{}", capital(name));
    let declared = interface.events.iter().map(|e| e.name.clone()).collect();
    let mut found = differences("event", &written().map(message).collect(), &declared);
    for event in &document.events {
        let names: Vec<String> = event.names.iter().map(message).collect();
        let own: Vec<&Message> = interface
            .events
            .iter()
            .filter(|message| names.contains(&message.name))
            .collect();
        if own.len() == names.len() {
            found.extend(content::findings(event, &own, &interface.messages));
        }
    }
    let folder = format!("registers/samples/{}", document.module);
    let samples: BTreeSet<String> = names(&root.join(&folder)).into_iter().collect();
    let wanted: BTreeSet<String> = written().map(|e| format!("{e}.json")).collect();
    for name in wanted.symmetric_difference(&samples) {
        found.push(format!(
            "{folder}/{name}: one sample for each event, no other file"
        ));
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
        let request = format!("{}Request", operation.name);
        let request = interface.messages.iter().find(|m| m.name == request);
        found.extend(
            own.into_iter()
                .flat_map(|m| method(document, operation, m, request)),
        );
    }
    found.extend(events(root, document, interface));
    if found.is_empty() {
        return Ok(());
    }
    Err(format!("{}:\n  {}", document.module, found.join("\n  ")))
}

#[cfg(test)]
#[path = "agree_tests.rs"]
mod tests;
