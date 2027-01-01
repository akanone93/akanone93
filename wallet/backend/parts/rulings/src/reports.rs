// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The definitions of reports (RPT-001 to RPT-003): the delivered ones, and those of the
//! institution and of its supervisor, one document for each.

use configuration::checks::Documents;
use kit_ids::StaffId;
use kit_program::run::StartFault;
use reporting::{
    Definition, ReportClass, ReportFormat, ReportKind, ReportPeriod, Template, check, delivered,
};
use serde_json::Value;

use crate::{count, documents, each, known, word};

fn format_of(value: &Value) -> Option<ReportFormat> {
    let word = value.as_str()?;
    let mut all = ReportFormat::ALL.iter().copied();
    all.find(|one| one.code() == word)
}

fn template(value: &Value) -> Option<Template> {
    Some(Template {
        format: format_of(value.get("format")?)?,
        root: word(value, "root")?,
        row: word(value, "row")?,
    })
}

fn definition(code: &str, value: &Value) -> Option<Definition> {
    let codes = |name| each(value, name, |one| one.as_str().map(str::to_owned));
    let found = Definition {
        code: code.to_owned(),
        version: count(value, "version")?,
        data_set: word(value, "dataSet")?,
        columns: codes("columns")?,
        filters: codes("filters")?,
        grouping: codes("grouping")?,
        period: known!(value, "period", ReportPeriod),
        formats: each(value, "formats", format_of)?,
        templates: each(value, "templates", template)?,
        class: known!(value, "class", ReportClass),
        owner: word(value, "owner")?,
        area: word(value, "area")?,
        receivers: each(value, "receivers", |one| StaffId::parse(one.as_str()?).ok())?,
        kind: known!(value, "kind", ReportKind),
        checks: codes("checks")?,
    };
    check(&found).is_ok().then_some(found)
}

/// Whether one may stand in the place of the other. Who may see a delivered report and which
/// rules apply to it is no choice of a document: a report of suspicions stays one.
fn replaces(new: &Definition, old: &Definition) -> bool {
    new.class == old.class && new.kind == old.kind && new.data_set == old.data_set
}

/// Every definition of this release.
///
/// # Errors
///
/// [`StartFault::Serve`] with the kind if one document cannot be used.
pub fn reports(all: &Documents) -> Result<Vec<Definition>, StartFault> {
    const KIND: &str = "reports";
    let mut found = delivered();
    for (code, document) in documents(all, KIND) {
        let new = definition(code, document).ok_or(StartFault::Serve(KIND))?;
        match found.iter_mut().find(|old| old.code == new.code) {
            Some(old) if replaces(&new, old) => *old = new,
            Some(_) => return Err(StartFault::Serve(KIND)),
            None => found.push(new),
        }
    }
    Ok(found)
}

/// When the return of a report is due (RPT-030).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DueRule {
    /// So many days after the last day of its period.
    pub days: u16,
    /// Whether only business days count.
    pub business: bool,
    /// The entry of `reporting.calendar` of the country pack that it answers.
    pub covers: Option<String>,
}

/// What is done with a report by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Its definition.
    pub code: String,
    /// The length of its periods.
    pub period: ReportPeriod,
    /// Whether it is made after the end of each period.
    pub scheduled: bool,
    /// When it is due at an authority.
    pub due: Option<DueRule>,
}

fn plan(code: &str, value: &Value) -> Option<Plan> {
    let plan = Plan {
        code: code.to_owned(),
        period: known!(value, "period", ReportPeriod),
        scheduled: match value.get("scheduled") {
            None => false,
            Some(said) => said.as_bool()?,
        },
        due: match value.get("due") {
            None => None,
            Some(due) => Some(DueRule {
                days: count(due, "days")?
                    .try_into()
                    .ok()
                    .filter(|days| *days > 0)?,
                business: due.get("business")?.as_bool()?,
                covers: match due.get("covers") {
                    None => None,
                    Some(_) => Some(word(due, "covers")?),
                },
            }),
        },
    };
    // A range has no end of its own, so that nothing can follow it.
    let asked = plan.scheduled || plan.due.is_some();
    (!asked || plan.period != ReportPeriod::Range).then_some(plan)
}

/// The reports of this release that are made or owed without anybody asking.
///
/// # Errors
///
/// [`StartFault::Serve`] with the kind if a plan cannot be used.
pub fn plans(all: &Documents) -> Result<Vec<Plan>, StartFault> {
    const KIND: &str = "reports";
    let plans = documents(all, KIND).map(|(code, document)| plan(code, document));
    let plans: Option<Vec<Plan>> = plans.collect();
    let plans = plans.ok_or(StartFault::Serve(KIND))?.into_iter();
    Ok(plans
        .filter(|one| one.scheduled || one.due.is_some())
        .collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use serde_json::json;

    use super::*;

    fn own() -> Value {
        json!({"version": 3, "dataSet": "wallets", "columns": [], "period": "month",
            "formats": ["csv", "xml"], "templates": [{"format": "xml", "root": "r", "row": "w"}],
            "class": "secret", "owner": "compliance", "area": "regulator", "kind": "regulatory"})
    }

    fn with(name: &str, document: Value) -> Result<Vec<Definition>, StartFault> {
        let key = ("reports".to_owned(), name.to_owned());
        reports(&[(key, document)].into_iter().collect())
    }

    // Verifies: RPT-001, RPT-002, RPT-003 (U).
    #[test]
    fn a_definition_of_the_institution_stands_beside_the_delivered_ones() {
        let fields = reporting::DATA_SETS
            .iter()
            .find(|set| set.code == "wallets");
        let mut good = own();
        good["columns"] = json!([fields.unwrap().fields[0].name]);
        let all = with("own_wallets", good.clone()).unwrap();
        assert_eq!(all.len(), delivered().len() + 1);
        assert_eq!(all.last().unwrap().version, 3);
        assert!(with("own_wallets", own()).is_err());
        for (field, value) in [
            ("columns", json!(["never_heard_of"])),
            ("class", json!("public")),
            ("templates", json!([])),
            ("dataSet", json!("everything")),
            ("receivers", json!(["somebody"])),
            ("version", json!(0)),
        ] {
            let mut bad = good.clone();
            bad[field] = value;
            assert!(with("own_wallets", bad).is_err(), "{field}");
        }
    }

    // Verifies: RPT-002 (S).
    #[test]
    fn no_document_opens_a_report_of_suspicions_to_more_eyes() {
        let old = delivered();
        let old = old
            .iter()
            .find(|d| d.kind == ReportKind::Suspicious)
            .unwrap();
        let mut same = json!({"version": 9, "dataSet": old.data_set, "columns": old.columns,
            "period": "month", "formats": ["csv"], "class": "secret", "owner": "compliance",
            "area": "regulator", "kind": "suspicious", "grouping": old.grouping});
        let found = with(&old.code, same.clone()).unwrap();
        assert_eq!(found.len(), delivered().len());
        assert!(found.iter().any(|d| d.code == old.code && d.version == 9));
        same["kind"] = json!("management");
        assert!(with(&old.code, same.clone()).is_err());
        same["kind"] = json!("suspicious");
        same["class"] = json!("confidential");
        assert!(with(&old.code, same).is_err());
    }

    // Verifies: RPT-030, CFG-001.
    #[test]
    fn a_report_over_a_range_is_neither_made_nor_owed_by_itself() {
        let read = |period: &str, due: Value| {
            let mut all = own();
            all["period"] = period.into();
            all["scheduled"] = json!(false);
            all["due"] = due;
            plan("own", &all)
        };
        let found = read(
            "month",
            json!({"days": 5, "business": true, "covers": "m5"}),
        )
        .unwrap();
        let rule = DueRule {
            days: 5,
            business: true,
            covers: Some("m5".to_owned()),
        };
        assert_eq!(found.due, Some(rule));
        assert_eq!(read("range", json!({"days": 5, "business": true})), None);
        assert_eq!(read("month", json!({"days": 0, "business": true})), None);
        assert_eq!(read("month", json!({"days": 5})), None);
    }
}
