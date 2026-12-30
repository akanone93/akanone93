// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The delivered roles of operations.md §14 (OPS-002). They are content, not rights: each stands
//! only after two access administrators have signed it with `staff.PutRole`, as every role of an
//! institution does.

use kit_contract::Code;
use serde_json::Value;

const ROLES: &str = include_str!("../roles.json");

/// Every delivered role with its rights.
///
/// Nothing for content that is not exactly a list of roles with names.
#[must_use]
pub fn delivered_roles() -> Option<Vec<(Code, Vec<Code>)>> {
    let code = |value: &Value| value.as_str().and_then(|t| Code::parse(t).ok());
    let all: Value = serde_json::from_str(ROLES).ok()?;
    let role = |one: &Value| {
        let rights = one.get("rights")?.as_array()?;
        // A right has dots, which a code keeps.
        let rights = rights.iter().map(code).collect::<Option<Vec<_>>>()?;
        Some((code(one.get("code")?)?, rights))
    };
    all.as_array()?.iter().map(role).collect()
}
