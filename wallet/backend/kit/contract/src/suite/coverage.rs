// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the samples of a module have to show.

use std::collections::BTreeSet;

use kit_errors::{Class, Code};

use crate::refusal::{general, unknown_code};
use crate::samples::Case;
use crate::{Access, Approval, Caller, ContractError, Heavier, Operation, registered};

/// Everything that the samples leave out.
pub(super) fn missing<E: ContractError>(
    table: &[Operation],
    cases: &[Case],
    elsewhere: &[Code],
) -> Vec<String> {
    let mut findings = codes::<E>(cases, elsewhere);
    for operation in table {
        let of = |c: &&Case| c.operation == operation.name;
        let own: Vec<&Case> = cases.iter().filter(of).collect();
        let name = operation.full_name;
        if own.iter().all(|c| c.answer.is_none()) {
            findings.push(format!("{name}: no sample with an answer"));
        }
        if let Some(finding) = foreign(operation, &own) {
            findings.push(format!("{name}: {finding}"));
        }
        for access in operation.access {
            let without = access.heavier.iter().filter(|h| !weighed(access, h, &own));
            findings.extend(without.map(|heavier| {
                let caller = access.caller.word();
                let when = heavier.when;
                format!(
                    "{name}: needs one request of the caller {caller} that is refused with \
                     WLT-0012 and answered with the heavier approval ({when})"
                )
            }));
        }
    }
    for case in cases {
        if !table.iter().any(|o| o.name == case.operation) {
            findings.push(format!("{}: no operation {}", case.name, case.operation));
        }
    }
    findings
}

/// Codes of the document without a variant, and codes without a sample.
fn codes<E: ContractError>(cases: &[Case], elsewhere: &[Code]) -> Vec<String> {
    let own = E::codes();
    let mut findings = Vec::new();
    let ends = cases.iter().filter_map(|c| {
        let refused = c.refusal.as_ref().map(|r| r.code.as_str());
        refused.or(c.unknown.as_ref().map(|u| u.code.as_str()))
    });
    let shown: BTreeSet<&str> = ends.collect();
    for code in E::documented() {
        let text = code.to_string();
        if !own.contains(code) && unknown_code(&text).is_none() {
            findings.push(format!("{code}: stands in the document and has no variant"));
        }
        // An alarm leaves the module as the general refusal, so no sample can show its code.
        if code.is_alarm() {
            continue;
        }
        match (shown.contains(text.as_str()), elsewhere.contains(code)) {
            (false, false) => findings.push(format!("{code}: no sample with this refusal")),
            (true, true) => findings.push(format!("{code}: has a sample and stands elsewhere")),
            _ => {}
        }
    }
    findings
}

/// An operation that a person can call with an ID needs a sample with that of somebody else.
fn foreign(operation: &Operation, own: &[&Case]) -> Option<&'static str> {
    let person = |a: &Access| a.caller.is_person();
    if !operation.takes_id || !operation.access.iter().any(person) {
        return None;
    }
    let by_person = |case: &Case| {
        let first = operation.access.first().map(|access| access.caller);
        let caller = case.caller.as_deref().map_or(first, Caller::named);
        caller.is_some_and(Caller::is_person)
    };
    let mut foreign = own.iter().filter(|c| c.foreign && by_person(c)).peekable();
    if foreign.peek().is_none() {
        return Some("needs a sample of a person with the object of somebody else, `foreign`");
    }
    let tells = |case: &Case| {
        let code = case.refusal.as_ref().and_then(|r| registered(&r.code));
        let class = code
            .and_then(general)
            .map(|e| kit_errors::Failure::from(e).class());
        matches!(
            class,
            Some(Class::PermissionDenied | Class::InvalidArgument)
        )
    };
    let told = foreign.any(|c| tells(c));
    told.then_some("the refusal of an object of somebody else must not say that it exists")
}

/// Whether the same request is refused with the lighter approval and answered with this one.
fn weighed(access: &Access, heavier: &Heavier, own: &[&Case]) -> bool {
    let by = |case: &Case| {
        case.caller
            .as_deref()
            .is_none_or(|word| word == access.caller.word())
    };
    let shows = |case: &Case, needs: &[Approval]| {
        case.approval().unwrap_or_else(|| access.needs.to_vec()) == needs
    };
    let refused = own.iter().filter(|c| {
        let code = c.refusal.as_ref().map(|r| r.code.as_str());
        by(c) && shows(c, access.needs) && code == Some("WLT-0012")
    });
    let mut requests = refused.map(|c| (&c.given, &c.request));
    requests.any(|request| {
        let answered = |c: &&&Case| c.answer.is_some() && by(c) && shows(c, heavier.needs);
        own.iter()
            .filter(answered)
            .any(|c| (&c.given, &c.request) == request)
    })
}
