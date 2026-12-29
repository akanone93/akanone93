// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of a definition (RPT-001, RPT-002). What is not known is refused.

use kit_ids::StaffId;

use crate::catalogue::{DATA_SETS, DataSet, Field, FieldType};
use crate::{ReportClass, ReportError, ReportFormat, ReportKind, ReportPeriod};

/// The most columns, filters and groups of one definition.
const MOST: usize = 100;

/// The element names of an `xml` file.
#[derive(Clone, Debug)]
pub struct Template {
    /// The format it is for.
    pub format: ReportFormat,
    /// Name of the outer element.
    pub root: String,
    /// Name of the element of one line.
    pub row: String,
}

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
    /// The templates.
    pub templates: Vec<Template>,
    /// Class.
    pub class: ReportClass,
    /// Role that owns it.
    pub owner: String,
    /// Area of the own reports of a member of staff.
    pub area: String,
    /// Members of staff who get the scheduled report.
    pub receivers: Vec<StaffId>,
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

/// Whether the columns, filters and groups fit together: nothing twice, only the filters that
/// a run can apply, and in a grouped report no column that the groups do not give.
fn shows(definition: &Definition, set: &DataSet) -> bool {
    let twice = |names: &[String]| {
        let mut seen = std::collections::BTreeSet::new();
        !names.iter().all(|name| seen.insert(name))
    };
    let amount = |name: &String| {
        let field = set.fields.iter().find(|field| field.name == name);
        field.is_some_and(|field| field.kind == FieldType::Amount)
    };
    let filters = ["business_date", "category", "party_id"];
    !twice(&definition.columns)
        && !twice(&definition.grouping)
        && definition
            .filters
            .iter()
            .all(|f| filters.contains(&f.as_str()))
        && !definition.grouping.iter().any(amount)
        && (definition.grouping.is_empty()
            || (definition.columns.iter())
                .all(|column| amount(column) || definition.grouping.contains(column)))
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
    if definition.receivers.len() > MOST || definition.templates.len() > MOST {
        return invalid;
    }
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
    // `xml` needs its template, with names that can stand in a file.
    let template = definition
        .templates
        .iter()
        .find(|template| template.format == ReportFormat::Xml);
    let needs_template = definition.formats.contains(&ReportFormat::Xml)
        && !template.is_some_and(|t| code_shaped(&t.root) && code_shaped(&t.row));
    let financial = definition.kind == ReportKind::Financial;
    let suspicious = definition.kind == ReportKind::Suspicious;
    if definition.formats.is_empty()
        || needs_template
        || !code_shaped(&definition.area)
        || !shows(definition, set)
        || (financial && !set.financial)
        || (suspicious && definition.class != ReportClass::Secret)
        || definition.checks.iter().any(|rule| !code_shaped(rule))
    {
        return invalid;
    }
    Ok(set)
}
