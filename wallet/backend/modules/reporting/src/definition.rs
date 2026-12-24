// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of a definition (RPT-001, RPT-002). What is not known is refused.

use crate::catalogue::{DATA_SETS, DataSet, Field};
use crate::{ReportClass, ReportError, ReportFormat, ReportKind, ReportPeriod};

/// The most columns, filters and groups of one definition.
const MOST: usize = 100;

/// A definition of the kind `reports`, as `configuration` holds it.
#[derive(Clone, Debug)]
pub struct Definition {
    /// Code.
    pub code: String,
    /// Version, from `configuration`.
    pub version: u32,
    /// Code of the data set.
    pub data_set: String,
    /// Field codes of the columns.
    pub columns: Vec<String>,
    /// Fields that are filtered.
    pub filters: Vec<String>,
    /// Fields that are grouped by.
    pub grouping: Vec<String>,
    /// Kind of period.
    pub period: ReportPeriod,
    /// File formats.
    pub formats: Vec<ReportFormat>,
    /// Formats for which a template is there.
    pub templates: Vec<ReportFormat>,
    /// Class.
    pub class: ReportClass,
    /// Role that owns it.
    pub owner: String,
    /// Which rules apply.
    pub kind: ReportKind,
    /// Codes of the check rules.
    pub checks: Vec<String>,
}

const fn rank(class: ReportClass) -> u8 {
    match class {
        ReportClass::Open => 0,
        ReportClass::Confidential => 1,
        ReportClass::Secret => 2,
    }
}

fn code_shaped(text: &str) -> bool {
    let first = text.starts_with(|c: char| c.is_ascii_lowercase());
    let rest = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    first && text.len() <= 64 && text.chars().all(rest)
}

fn known(set: &DataSet, name: &str) -> Result<&'static Field, ReportError> {
    let found = set.fields.iter().find(|field| field.name == name);
    found.ok_or(ReportError::DefinitionInvalid)
}

/// Whether the definition may be used.
///
/// # Errors
/// `WLT-2550` for an unknown data set or field, a column above the class, a format without its
/// template, a financial report on data that is not of closed days, and for what is empty,
/// malformed or too large.
pub fn check(definition: &Definition) -> Result<&'static DataSet, ReportError> {
    let invalid = Err(ReportError::DefinitionInvalid);
    if !code_shaped(&definition.code) || definition.version == 0 || definition.owner.is_empty() {
        return invalid;
    }
    let lists = [
        &definition.columns,
        &definition.filters,
        &definition.grouping,
        &definition.checks,
    ];
    if definition.columns.is_empty() || lists.iter().any(|list| list.len() > MOST) {
        return invalid;
    }
    let set = DATA_SETS.iter().find(|set| set.code == definition.data_set);
    let set = set.ok_or(ReportError::DefinitionInvalid)?;
    // A filter or group shows as much as a column does.
    let used = definition.columns.iter().chain(&definition.filters);
    for name in used.chain(&definition.grouping) {
        if rank(known(set, name)?.class) > rank(definition.class) {
            return invalid;
        }
    }
    // Text, sheet and page formats are written by the module; `xml` needs its template.
    let needs_template = definition.formats.contains(&ReportFormat::Xml)
        && !definition.templates.contains(&ReportFormat::Xml);
    let financial = definition.kind == ReportKind::Financial;
    let suspicious = definition.kind == ReportKind::Suspicious;
    if definition.formats.is_empty()
        || needs_template
        || (financial && !set.financial)
        || (suspicious && definition.class != ReportClass::Secret)
        || definition.checks.iter().any(|rule| !code_shaped(rule))
    {
        return invalid;
    }
    Ok(set)
}
