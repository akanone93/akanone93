// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The registers of settings, rights and purposes.

use kit_contract::{Caller, Value};
use serde_json::json;

use crate::Files;
use crate::document::{Document, Grant, Operation};

fn grants(all: &[Grant]) -> Value {
    all.iter()
        .map(|grant| {
            json!({
                "name": grant.name,
                "allows": grant.allows,
                "operations": grant.operations,
                "text": grant.text,
            })
        })
        .collect()
}

fn settings(document: &Document) -> Value {
    let one = |setting: &crate::document::Setting| {
        json!({
            "keys": setting.keys,
            "default": setting.default,
            "bounds": setting.bounds,
            "setBy": setting.set_by,
            "change": setting.change,
        })
    };
    document.settings.iter().map(one).collect()
}

/// An operation that a program may call without a person, with the purpose of the document.
fn purpose(package: &str, operation: &Operation) -> Option<Value> {
    let programs = [Caller::System, Caller::Connector];
    let access = operation
        .access
        .iter()
        .find(|a| programs.contains(&a.caller))?;
    Some(json!({
        "operation": format!("{package}.{}", operation.name),
        "purpose": operation.purpose,
        "only": access.only,
        "condition": access.condition,
    }))
}

/// Adds the three registers of a module.
pub(crate) fn render(document: &Document, files: &mut Files) -> Result<(), String> {
    let package = &document.package;
    let callers: Vec<Value> = document
        .callers
        .iter()
        .map(|caller| json!({ "module": caller.module, "only": caller.only }))
        .collect();
    let operations = document.operations.iter();
    let purposes: Vec<Value> = operations.filter_map(|o| purpose(package, o)).collect();
    let registers = [
        (
            "settings",
            json!({ "module": document.module, "settings": settings(document) }),
        ),
        (
            "rights",
            json!({
                "module": document.module,
                "permissions": grants(&document.permissions),
                "rights": grants(&document.rights),
            }),
        ),
        (
            "purposes",
            json!({ "module": document.module, "callers": callers, "operations": purposes }),
        ),
    ];
    for (name, register) in registers {
        let text = serde_json::to_string_pretty(&register).map_err(|e| e.to_string())?;
        files.insert(
            format!("registers/{name}/{}.json", document.module),
            text + "\n",
        );
    }
    Ok(())
}
