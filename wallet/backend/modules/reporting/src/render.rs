// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The bytes of a file. They depend on the lines and the definition only, never on the time
//! or the requester, so that equal data gives an equal file (RPT-012). Amounts have the
//! decimals of their currency (RPT-014).

use std::fmt::Write as _;

use kit_money::{Currency, Money};

use crate::Fault;
use crate::queries::LineRow;
use crate::runs::Spec;

/// The text of a cell. Stored values are codes, dates, numbers and IDs; anything that could
/// be read as a formula or as markup is refused.
fn safe(text: String) -> Result<String, Fault> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    let negative = |rest: &str| rest.starts_with(|c: char| c.is_ascii_digit());
    let start = text.strip_prefix('-').is_none_or(negative);
    if start && text.chars().all(allowed) {
        Ok(text)
    } else {
        Err(Fault::Damaged("cell"))
    }
}

fn amount(currency: Option<&str>, minor_units: Option<i64>) -> Result<(String, String), Fault> {
    let (Some(currency), Some(minor_units)) = (currency, minor_units) else {
        return Ok((String::new(), String::new()));
    };
    let parsed = Currency::parse(currency).map_err(|_| Fault::Damaged("currency"))?;
    let text = Money::new(parsed, minor_units).to_decimal_text();
    Ok((safe(text)?, safe(currency.to_owned())?))
}

/// The names of the columns of the file.
fn names(spec: &Spec) -> Vec<&str> {
    let mut names = Vec::new();
    for column in &spec.columns {
        names.push(column.as_str());
        if column == "amount" {
            names.push("currency");
        }
    }
    if !spec.grouping.is_empty() {
        names.push("records");
    }
    names
}

fn cells(spec: &Spec, line: &LineRow) -> Result<Vec<String>, Fault> {
    let (_, day, category, currency, minor_units, records, party, detail) = line;
    let (amount, currency) = amount(currency.as_deref(), *minor_units)?;
    let text = |value: &Option<String>| safe(value.clone().unwrap_or_default());
    names(spec)
        .into_iter()
        .map(|name| match name {
            "business_date" => text(day),
            "category" => text(category),
            "party_id" => text(party),
            "residence" => text(detail),
            "amount" => Ok(amount.clone()),
            "currency" => Ok(currency.clone()),
            "records" => Ok(records.to_string()),
            _ => Err(Fault::Damaged("column")),
        })
        .collect()
}

fn xml(spec: &Spec) -> Option<(&str, &str)> {
    let names = spec.xml.as_ref().filter(|_| spec.format == "xml");
    names.map(|(root, row)| (root.as_str(), row.as_str()))
}

pub(crate) fn head(spec: &Spec) -> String {
    match xml(spec) {
        Some((root, _)) => format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<{root}>\n"),
        None => format!("{}\n", names(spec).join(",")),
    }
}

pub(crate) fn line(spec: &Spec, row: &LineRow) -> Result<String, Fault> {
    let cells = cells(spec, row)?;
    let Some((_, element)) = xml(spec) else {
        return Ok(format!("{}\n", cells.join(",")));
    };
    let mut text = format!("<{element}>");
    for (name, value) in names(spec).into_iter().zip(cells) {
        // Writing into a text cannot fail.
        let _ = write!(text, "<{name}>{value}</{name}>");
    }
    let _ = writeln!(text, "</{element}>");
    Ok(text)
}

/// The total of one currency, as the ledger states it (RPT-011).
pub(crate) fn total(spec: &Spec, currency: &str, sum: i64) -> Result<String, Fault> {
    let (value, currency) = amount(Some(currency), Some(sum))?;
    if xml(spec).is_some() {
        return Ok(format!("<total currency=\"{currency}\">{value}</total>\n"));
    }
    let mut label = Some("total".to_owned());
    let cells: Vec<String> = names(spec)
        .into_iter()
        .map(|name| match name {
            "amount" => value.clone(),
            "currency" => currency.clone(),
            "records" => String::new(),
            _ => label.take().unwrap_or_default(),
        })
        .collect();
    Ok(format!("{}\n", cells.join(",")))
}

pub(crate) fn foot(spec: &Spec) -> String {
    xml(spec).map_or_else(String::new, |(root, _)| format!("</{root}>\n"))
}
