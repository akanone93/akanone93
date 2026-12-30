// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Name and address forms of the parts of the country pack (`RCH-023`). A single name is a
//! whole name, and a postcode is asked only where the country uses one.

use std::collections::BTreeMap;

use kit_errors::GeneralError;

use crate::script::clean;

/// Characters of a whole name, at least and at most.
pub const NAME_LENGTH: (usize, usize) = (2, 200);

/// A part of an address as the country pack states it.
#[derive(Clone, Debug)]
pub struct AddressPart {
    /// Its code, such as `town` or `postcode`.
    pub code: String,
    /// Whether an address must have it.
    pub required: bool,
}

/// The values by part, cleaned and without spaces at the ends; empty ones are left out. A part
/// that the country pack does not name is refused.
fn cleaned<'a>(
    values: &BTreeMap<String, String>,
    known: impl Fn(&str) -> bool + 'a,
    field: &'static str,
) -> Result<BTreeMap<String, String>, GeneralError> {
    let refused = GeneralError::InvalidRequest { field };
    if !values.keys().all(|key| known(key)) {
        return Err(refused);
    }
    let values = values
        .iter()
        .map(|(k, v)| (k.clone(), clean(v).trim().to_owned()));
    Ok(values.filter(|(_, v)| !v.is_empty()).collect())
}

/// Checks a name of the parts of the country pack. No part is demanded by itself: a person may
/// have one name.
///
/// # Errors
/// `InvalidRequest` for an unknown part or a whole name outside [`NAME_LENGTH`].
pub fn check_name(
    parts: &[&str],
    values: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, GeneralError> {
    let values = cleaned(values, |key| parts.contains(&key), "name")?;
    let letters: usize = values.values().map(|v| v.chars().count()).sum();
    let length = letters.saturating_add(values.len().saturating_sub(1));
    if !(NAME_LENGTH.0..=NAME_LENGTH.1).contains(&length) {
        return Err(GeneralError::InvalidRequest { field: "name" });
    }
    Ok(values)
}

/// Checks an address. A postcode is never demanded where the country does not use one.
///
/// # Errors
/// `InvalidRequest` for an unknown part, a part that is missing or one longer than a name.
pub fn check_address(
    parts: &[AddressPart],
    uses_postcode: bool,
    values: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, GeneralError> {
    let refused = GeneralError::InvalidRequest { field: "address" };
    let known = |key: &str| parts.iter().any(|part| part.code == key);
    let values = cleaned(values, known, "address")?;
    let demanded = parts
        .iter()
        .filter(|part| part.required && (uses_postcode || part.code != "postcode"));
    let complete = demanded
        .map(|part| &part.code)
        .all(|c| values.contains_key(c));
    let short = values.values().all(|v| v.chars().count() <= NAME_LENGTH.1);
    if !complete || !short || values.is_empty() {
        return Err(refused);
    }
    Ok(values)
}
