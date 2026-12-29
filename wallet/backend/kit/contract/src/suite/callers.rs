// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who is let in, and what a caller cannot leave out.

use serde_json::Value;

use super::{Bench, ask_for, call_of, code_of, ending, request_of};
use crate::samples::Case;
use crate::testing::{Ask, Less};
use crate::{Access, Approval, Assurance, Body, Caller, Door, Module, Operation};

/// The codes of a call that was not let in.
const KEPT_OUT: [&str; 6] = [
    "WLT-0003", "WLT-0005", "WLT-0012", "WLT-0013", "WLT-0015", "WLT-2150",
];

/// The code of a missing right.
const fn closed(caller: Caller) -> &'static str {
    match caller {
        Caller::Business => "WLT-2150",
        _ => "WLT-0005",
    }
}

/// Checks every kind of caller of an operation, and an unknown field.
pub(super) async fn check<B: Bench>(
    bench: &B,
    operation: &'static Operation,
    good: &Case,
    own: &[&Case],
) -> Vec<String> {
    let mut findings = Vec::new();
    for access in operation.access {
        let word = access.caller.word();
        let of = |c: &&&Case| c.answer.is_some() && c.caller.as_deref() == Some(word);
        let case = own.iter().find(of).map_or(good, |case| *case);
        // No row of a table of rights names the operation: closed to all of these persons.
        let company = matches!(access.caller, Caller::Business | Caller::Merchant);
        if company && operation.of_others().next().is_none() {
            let ask = Ask::by(operation, access);
            let finding = kept_out(bench, operation, case, &ask, closed(access.caller)).await;
            findings.extend(finding.map(|found| format!("the caller {word}: {found}")));
            continue;
        }
        for (who, ask) in members(operation, access, case) {
            if let Err(finding) = let_in(bench, operation, case, &ask).await {
                findings.push(format!("{who}: {finding}"));
            }
        }
        for (what, ask, wanted) in lacking(operation, access) {
            let finding = kept_out(bench, operation, case, &ask, wanted).await;
            findings.extend(finding.map(|found| format!("the caller {word} {what}: {found}")));
        }
    }
    for (who, ask) in strangers(operation) {
        let finding = kept_out(bench, operation, good, &ask, "WLT-0005").await;
        findings.extend(finding.map(|found| format!("{who}, who is not named: {found}")));
    }
    findings.extend(unknown_field(bench, operation, good).await.err());
    findings
}

/// Every module and connector of a line of the declaration, or the one kind of person.
fn members(operation: &'static Operation, access: &Access, case: &Case) -> Vec<(String, Ask)> {
    let word = access.caller.word();
    let mut ask = Ask::by(operation, access);
    if case.caller.as_deref().is_none_or(|own| own == word)
        && let Some(approval) = case.approval()
    {
        ask = ask.showing(&approval);
    }
    let modules = access.modules.iter().map(|module| {
        let who = format!("the module {}", module.name());
        (who, ask.clone().from_module(*module))
    });
    let connectors = access.connectors.iter().map(|name| {
        let who = format!("the connector {name}");
        (who, ask.clone().from_connector(name))
    });
    let mut all: Vec<(String, Ask)> = modules.chain(connectors).collect();
    if all.is_empty() {
        all.push((format!("the caller {word}"), ask));
    }
    all
}

/// The same caller with one thing less, and the code that it gets.
fn lacking(
    operation: &'static Operation,
    access: &Access,
) -> Vec<(&'static str, Ask, &'static str)> {
    let ask = Ask::by(operation, access);
    let caller = access.caller;
    let needs = |word| access.needs.contains(&word);
    let mut all = Vec::new();
    let mut lack = |applies: bool, what, ask: Ask, code| {
        if applies {
            all.push((what, ask, code));
        }
    };
    let signs = needs(Approval::Approve) || needs(Approval::ApprovePlus);
    let less = |less| ask.clone().without(less);
    let showing = |words: &[Approval]| ask.clone().showing(words);
    let signed_in = caller.is_person() && (signs || needs(Approval::Session));
    lack(
        signed_in,
        "without a sign-in",
        less(Less::SignIn),
        "WLT-0003",
    );
    let session = showing(&[Approval::Session]);
    lack(signs, "without an approval", session, "WLT-0012");
    lack(
        signs,
        "with the approval of another act",
        less(Less::Act),
        "WLT-0012",
    );
    let one = showing(&[Approval::Approve]);
    lack(
        needs(Approval::ApprovePlus),
        "with the lighter approval",
        one,
        "WLT-0012",
    );
    let staff = caller == Caller::Staff && operation.of_staff().next().is_some();
    lack(
        staff,
        "without the permission",
        less(Less::Right),
        "WLT-0005",
    );
    let alone = showing(&[Approval::Permission, Approval::Reason]);
    lack(
        needs(Approval::FourEyes),
        "with one signature",
        alone,
        "WLT-0012",
    );
    let mut silent = access.needs.to_vec();
    silent.retain(|word| *word != Approval::Reason);
    lack(
        needs(Approval::Reason),
        "without a reason",
        showing(&silent),
        "WLT-0012",
    );
    let right = caller.acts_for_another() && operation.of_others().next().is_some();
    lack(
        right,
        "without the right",
        less(Less::Right),
        closed(caller),
    );
    let feature = !operation.feature.is_empty();
    lack(
        feature,
        "while the feature is off",
        less(Less::Feature),
        "WLT-0013",
    );
    let device = caller.is_person() && operation.assurance > Assurance::Al0;
    lack(device, "on a weaker device", less(Less::Device), "WLT-0015");
    lack(
        operation.changes(),
        "without a key",
        less(Less::Key),
        "WLT-0002",
    );
    all
}

/// Every kind of caller that is not named, and a module and a connector that is not.
fn strangers(operation: &'static Operation) -> Vec<(String, Ask)> {
    let named = |caller| operation.access.iter().find(|a| a.caller == caller);
    let open = named(Caller::Public).is_some();
    let mut all = Vec::new();
    for caller in Caller::ALL {
        let let_in = named(caller).is_some() || open && caller.is_person();
        if !let_in {
            let who = format!("the caller {}", caller.word());
            all.push((who, Ask::stranger(operation, caller)));
        }
    }
    if let Some(access) = named(Caller::System) {
        let other = Module::ALL.iter().find(|m| !access.modules.contains(m));
        all.extend(other.map(|module| {
            let who = format!("the module {}", module.name());
            (who, Ask::by(operation, access).from_module(*module))
        }));
    }
    if let Some(access) = named(Caller::Connector).filter(|a| !a.connectors.is_empty()) {
        let ask = Ask::by(operation, access).from_connector("unnamed");
        all.push(("the connector unnamed".to_owned(), ask));
    }
    all
}

async fn let_in<B: Bench>(
    bench: &B,
    operation: &Operation,
    case: &Case,
    ask: &Ask,
) -> Result<(), String> {
    let call = call_of(ask)?;
    let door = bench.stage(&case.given).await;
    let outcome = door
        .call(&call, operation.name, Body::new(request_of(case)))
        .await;
    let code = code_of(&outcome);
    if KEPT_OUT.contains(&code.as_str()) || code == "WLT-0001" {
        return Err(format!("is declared and refused with {code}"));
    }
    Ok(())
}

async fn kept_out<B: Bench>(
    bench: &B,
    operation: &Operation,
    case: &Case,
    ask: &Ask,
    wanted: &str,
) -> Option<String> {
    let call = match call_of(ask) {
        Ok(call) => call,
        Err(fault) => return Some(fault),
    };
    let door = bench.stage(&case.given).await;
    let outcome = door
        .call(&call, operation.name, Body::new(request_of(case)))
        .await;
    let effects = bench.effects(&door).await;
    if code_of(&outcome) != wanted {
        return Some(format!("{} instead of {wanted}", ending(&outcome)));
    }
    (effects > 0).then(|| "is refused and has an effect".to_owned())
}

async fn unknown_field<B: Bench>(
    bench: &B,
    operation: &'static Operation,
    good: &Case,
) -> Result<(), String> {
    let call = call_of(&ask_for(operation, good)?)?;
    let mut request = request_of(good);
    if let Value::Object(fields) = &mut request {
        fields.insert("notAField".to_owned(), Value::Bool(true));
    }
    let door = bench.stage(&good.given).await;
    let outcome = door.call(&call, operation.name, Body::new(request)).await;
    if code_of(&outcome) == "WLT-0002" {
        return Ok(());
    }
    Err(format!(
        "an unknown field: {} instead of WLT-0002",
        ending(&outcome)
    ))
}
