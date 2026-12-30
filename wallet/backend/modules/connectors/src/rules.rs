// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the signed document narrows beside the operations (§15.1). Whatever is absent is not
//! allowed, except hours, without which a connector is always open.

use kit_contract::Value;
use kit_ids::{CalendarDate, Instant};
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
    /// The last check of the outside model behind the answers; none where there is no model or
    /// it was never checked.
    pub model: Option<ModelCheck>,
}

/// The last check of a score or model against the results of the institution (`RSK-112`). Its
/// figures stand in the signed document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelCheck {
    /// Who answers for the model in the institution, by post.
    pub owner: String,
    /// The version of the model that was checked.
    pub version: String,
    /// The day of the check, `YYYY-MM-DD`.
    pub checked_on: String,
}

/// The operations whose answers come from a model of the outside system.
pub(crate) const MODELLED: [&str; 2] = ["RequestDecision", "ScorePayment"];

/// Whether a check of this day still holds: it is not from the future and younger than so many
/// months, each counted as 30 days. Without a rule on the age no check holds.
pub(crate) fn check_holds(checked_on: Option<&str>, months: Option<u32>, now: Instant) -> bool {
    let read = |text: &str| CalendarDate::parse(text).ok();
    let today = now.to_string();
    let today = today.get(..10).and_then(read);
    let last = checked_on.and_then(read).and_then(|day| {
        let days = i32::try_from(months?.checked_mul(30)?).ok()?;
        Some((day, day.plus_days(days)?))
    });
    matches!((today, last), (Some(today), Some((from, until))) if from <= today && today <= until)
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
        let mut all = json!({"hours": self.hours, "sender_addresses": self.sender_addresses,
            "callbacks": callbacks, "files": files, "translations": translations,
            "outgoing": self.outgoing, "payment_files_every_day": self.payment_files_every_day});
        if let (Some(model), Some(all)) = (&self.model, all.as_object_mut()) {
            let model = json!({"owner": model.owner, "version": model.version,
                "checked_on": model.checked_on});
            all.insert("model".to_owned(), model);
        }
        all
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

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: RSK-112 (U).
    #[test]
    fn a_check_holds_from_its_day_until_the_months_are_over() {
        let at = |day: i64| Instant::from_unix_millis(1_796_000_000_000 + day * 86_400_000);
        let now = |day| at(day).unwrap_or_else(|_| unreachable!());
        let day = Some("2026-11-29");
        assert!(check_holds(day, Some(1), now(0)));
        assert!(check_holds(day, Some(1), now(29)));
        assert!(!check_holds(day, Some(1), now(30)));
        assert!(!check_holds(day, None, now(0)));
        assert!(!check_holds(day, Some(u32::MAX), now(0)));
        assert!(!check_holds(None, Some(1), now(0)));
        assert!(!check_holds(Some("2026-12-31"), Some(1), now(0)));
        assert!(!check_holds(Some("soon"), Some(1), now(0)));
    }
}
