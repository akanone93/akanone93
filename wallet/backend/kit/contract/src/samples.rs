// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The form of `cases.json`: samples for the suite, and the script of a fake.

use serde::Deserialize;
use serde_json::Value;

use crate::Object;

/// One request with the answer or refusal it gets.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Case {
    /// What the case shows, for messages of a test.
    pub(crate) name: String,
    /// The operation without the package.
    pub(crate) operation: String,
    /// The situation before the request; empty for the ordinary one.
    #[serde(default)]
    pub(crate) given: String,
    /// The word of the caller; the first of the declaration if absent.
    #[serde(default)]
    #[cfg_attr(
        not(feature = "suite"),
        expect(dead_code, reason = "only the suite reads it")
    )]
    pub(crate) caller: Option<String>,
    /// The request; in a script an absent one stands for every request.
    #[serde(default)]
    pub(crate) request: Option<Value>,
    #[serde(default)]
    pub(crate) answer: Option<Value>,
    #[serde(default)]
    pub(crate) refusal: Option<RefusalCase>,
    /// Paths of the answer that differ from run to run, such as `account.id`. A `*` stands for
    /// every entry of a list.
    #[serde(default)]
    #[cfg_attr(
        not(feature = "suite"),
        expect(dead_code, reason = "only the suite reads it")
    )]
    pub(crate) varies: Vec<String>,
}

/// An expected refusal.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RefusalCase {
    /// The code `WLT-NNNN`.
    pub(crate) code: String,
    /// The values of the error.
    #[serde(default)]
    pub(crate) values: Object,
}

/// Reads the cases and refuses one that has not exactly one of answer and refusal.
pub(crate) fn read(text: &str) -> Result<Vec<Case>, String> {
    let cases: Vec<Case> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    match cases
        .iter()
        .find(|c| c.answer.is_some() == c.refusal.is_some())
    {
        Some(case) => Err(format!(
            "{}: needs either an answer or a refusal",
            case.name
        )),
        None => Ok(cases),
    }
}
