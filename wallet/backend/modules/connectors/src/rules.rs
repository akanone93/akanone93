// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the signed document narrows beside the operations (§15.1). Whatever is absent is not
//! allowed, except hours, without which a connector is always open.

use kit_contract::Value;
use serde_json::json;

use crate::fault::Fault;

/// One callback of the contract as the connector offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackSpec {
    /// Name of the contract.
    pub name: String,
    /// Module that stores it ("Goes to").
    pub owner: String,
    /// Whether it carries the result of a call, which must then be found.
    pub result: bool,
}

/// One kind of incoming file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSpec {
    /// Kind of file.
    pub kind: String,
    /// Module that stores its lines.
    pub owner: String,
    /// Minute of the day (UTC) at which it is expected.
    pub due_minute: u16,
    /// Whether only the business days of the calendar bring one.
    pub business_days: bool,
}

/// The translation of one external code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    /// Code of the external system.
    pub code: String,
    /// Reason of the error catalogue.
    pub reason: String,
    /// Key of the text for a customer.
    pub text_key: String,
}

/// The rest of a registration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    /// Daily windows in minutes of the day (UTC), from included, until excluded.
    pub hours: Vec<(u16, u16)>,
    /// Addresses from which callbacks are taken.
    pub sender_addresses: Vec<String>,
    /// Callbacks.
    pub callbacks: Vec<CallbackSpec>,
    /// Incoming files.
    pub files: Vec<FileSpec>,
    /// Translations of external codes.
    pub translations: Vec<Translation>,
    /// Operations with `way: file`: their requests leave only in a payment file.
    pub outgoing: Vec<String>,
    /// Whether payment files leave every day; otherwise on business days only.
    pub payment_files_every_day: bool,
}

impl Rules {
    pub(crate) fn json(&self) -> Value {
        let callbacks: Vec<Value> = self
            .callbacks
            .iter()
            .map(|c| json!({"name": c.name, "owner": c.owner, "result": c.result}))
            .collect();
        let files: Vec<Value> = self
            .files
            .iter()
            .map(|f| {
                json!({"kind": f.kind, "owner": f.owner, "due_minute": f.due_minute,
                    "business_days": f.business_days})
            })
            .collect();
        let translations: Vec<Value> = self
            .translations
            .iter()
            .map(|t| json!({"code": t.code, "reason": t.reason, "text_key": t.text_key}))
            .collect();
        json!({"hours": self.hours, "sender_addresses": self.sender_addresses,
            "callbacks": callbacks, "files": files, "translations": translations,
            "outgoing": self.outgoing, "payment_files_every_day": self.payment_files_every_day})
    }
}

/// Whether the minute of the day lies in one of the windows; no window means always.
pub(crate) fn within(hours: &str, minute: i64) -> Result<bool, Fault> {
    let windows: Vec<(i64, i64)> = serde_json::from_str(hours).map_err(|_| Fault::Damaged)?;
    Ok(windows.is_empty()
        || windows
            .iter()
            .any(|(from, until)| (*from..*until).contains(&minute)))
}
