// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the file of a module says about its interface.

use kit_contract::shared;

use crate::access::{self, Access};
use crate::map::{Map, Neighbour};
use crate::tables::{Row, headers, parts, rows, terms, without_links};

#[derive(Debug)]
pub(crate) struct Operation {
    /// Name without the package.
    pub(crate) name: String,
    pub(crate) purpose: String,
    pub(crate) access: Vec<Access>,
}

/// The events of one row.
#[derive(Debug)]
pub(crate) struct Event {
    /// Names without the package.
    pub(crate) names: Vec<String>,
    /// The words of the column `Content`.
    pub(crate) content: String,
}

#[derive(Debug)]
pub(crate) struct Setting {
    pub(crate) keys: Vec<String>,
    pub(crate) default: String,
    pub(crate) bounds: String,
    pub(crate) set_by: Vec<String>,
    pub(crate) change: String,
}

/// A permission of staff, or a right of a company or shop.
#[derive(Debug)]
pub(crate) struct Grant {
    pub(crate) name: String,
    pub(crate) allows: String,
    /// Full names of the operations of this module.
    pub(crate) operations: Vec<String>,
    /// The cell as it is written, since it can hold more than names.
    pub(crate) text: String,
}

#[derive(Debug)]
pub(crate) struct Document {
    pub(crate) module: String,
    pub(crate) package: String,
    /// Full names of all operations, those of shared interfaces included.
    pub(crate) purposes: Vec<String>,
    pub(crate) operations: Vec<Operation>,
    pub(crate) events: Vec<Event>,
    pub(crate) settings: Vec<Setting>,
    pub(crate) permissions: Vec<Grant>,
    pub(crate) rights: Vec<Grant>,
    pub(crate) callers: Vec<Neighbour>,
}

/// Names of a cell: the first carries the package, the others may leave it out.
fn names(package: &str, cell: &str) -> Vec<String> {
    let prefix = format!("{package}.");
    terms(cell)
        .iter()
        .filter_map(|term| {
            let name = term.strip_prefix(&prefix).unwrap_or(term);
            let plain = name.bytes().all(|b| b.is_ascii_alphanumeric());
            (plain && !name.is_empty()).then(|| name.to_owned())
        })
        .collect()
}

/// The shared interface that a row implements: its purpose is nothing but the name of one.
fn shared(row: &Row) -> Option<&'static str> {
    let purpose = row.cell(2).trim();
    let name = purpose.strip_prefix('`')?.strip_suffix('`')?;
    shared::NAMES.iter().copied().find(|known| *known == name)
}

/// The operations of a row; none for a shared interface, which `kit-contract` declares.
fn operations(
    module: &str,
    package: &str,
    map: &Map,
    signed_in: &[String],
    row: &Row,
) -> Result<Vec<Operation>, String> {
    let names = names(package, row.cell(0));
    if names.is_empty() {
        return Err("no operation in this row".to_owned());
    }
    if let Some(name) = shared(row) {
        let known = row.cell(1) == "`system`" && row.cell(3) == "`none`";
        return if known {
            Ok(Vec::new())
        } else {
            Err(format!("{name} is called by `system` with `none`"))
        };
    }
    let listed = names.iter().filter(|name| signed_in.contains(name)).count();
    if listed > 0 && listed < names.len() {
        return Err(format!(
            "the row \"{EVERY}\" names only a part of these operations"
        ));
    }
    let access = access::read(module, row.cell(1), row.cell(3), listed > 0, map)?;
    let all = access.iter().flat_map(|a| a.modules.clone());
    if let Some(from) = map.beyond_reads(module, &names, &all.collect::<Vec<_>>()) {
        return Err(format!(
            "the module map lets {from} read something else of {module}"
        ));
    }
    let one = |name| Operation {
        name,
        purpose: without_links(row.cell(2)),
        access: access.clone(),
    };
    Ok(names.into_iter().map(one).collect())
}

fn setting(row: &Row) -> Result<Setting, String> {
    let keys = terms(row.cell(0));
    if keys.is_empty() || (1..5).any(|place| row.cell(place).is_empty()) {
        return Err("an incomplete setting".to_owned());
    }
    Ok(Setting {
        keys,
        default: without_links(row.cell(1)),
        bounds: without_links(row.cell(2)),
        set_by: parts(row.cell(3)),
        change: row.cell(4).to_owned(),
    })
}

/// The first cell of the one row of the permission table that is no permission: what every
/// person of the staff may do once signed in.
const EVERY: &str = "Every person signed in";

const PERMISSIONS: [&str; 3] = ["Permission", "Allows", "Operations"];

/// The operations of that row, without the package. Every name in it has to be read as one.
fn every_signed_in(package: &str, file: &str, text: &str) -> Result<Vec<String>, String> {
    let read = |row: &Row| {
        if row.cell(0) != EVERY {
            return Ok(Vec::new());
        }
        let found = names(package, row.cell(2));
        if found.is_empty() || found.len() != terms(row.cell(2)).len() {
            return Err(format!("\"{EVERY}\" names something that is no operation"));
        }
        Ok(found)
    };
    all(file, text, &PERMISSIONS, read)
}

/// Refuses a name of that row that no operation has, or that a permission names as well.
fn only_signed_in(document: &Document, signed_in: &[String]) -> Result<(), String> {
    let package = &document.package;
    for name in signed_in {
        let known = document.operations.iter().any(|o| o.name == *name);
        let full = format!("{package}.{name}");
        let mut grants = document.permissions.iter();
        if !known {
            return Err(format!("\"{EVERY}\" names {full}, which is no operation"));
        }
        if grants.any(|grant| grant.operations.contains(&full)) {
            return Err(format!("{full} has a permission and stands in \"{EVERY}\""));
        }
    }
    Ok(())
}

fn grant(package: &str, known: &[Operation], row: &Row) -> Result<Vec<Grant>, String> {
    if row.cell(0) == EVERY {
        return Ok(Vec::new());
    }
    let named = terms(row.cell(0));
    if named.is_empty() {
        return Err("no name in this row".to_owned());
    }
    let operations: Vec<String> = names(package, row.cell(2))
        .into_iter()
        .filter(|name| known.iter().any(|operation| operation.name == *name))
        .map(|name| format!("{package}.{name}"))
        .collect();
    let one = |name| Grant {
        name,
        allows: without_links(row.cell(1)),
        operations: operations.clone(),
        text: without_links(row.cell(2)),
    };
    Ok(named.into_iter().map(one).collect())
}

/// Applies `read` to every row of the tables with this header and joins the results.
fn all<T>(
    file: &str,
    text: &str,
    header: &[&str],
    read: impl Fn(&Row) -> Result<Vec<T>, String>,
) -> Result<Vec<T>, String> {
    let mut found = Vec::new();
    for row in rows(file, text, header)? {
        found.extend(read(&row).map_err(|fault| format!("{file}:{}: {fault}", row.line))?);
    }
    Ok(found)
}

/// The full names of all operations of a module, which it can state as its purpose. Only the
/// names are read, so that a document can be named by others before it can be read whole.
pub(crate) fn purposes(package: &str, file: &str, text: &str) -> Result<Vec<String>, String> {
    let named = |row: &Row| {
        let names = names(package, row.cell(0)).into_iter();
        Ok(names.map(|name| format!("{package}.{name}")).collect())
    };
    all(file, text, &OPERATIONS, named)
}

const OPERATIONS: [&str; 4] = ["Operation", "Caller", "Purpose", "Approval"];

/// Reads the document of a module. Whatever cannot be read for certain is refused with file
/// and line.
pub(crate) fn read(module: &str, file: &str, text: &str, map: &Map) -> Result<Document, String> {
    let own = map.module(module);
    let package = own.ok_or(format!("docs/module-map.md: no module {module}"))?;
    let package = package.package.clone();
    headers(file, text)?;
    let signed_in = every_signed_in(&package, file, text)?;
    let read = |row: &Row| operations(module, &package, map, &signed_in, row);
    let operations = all(file, text, &OPERATIONS, read)?;
    if operations.is_empty() {
        return Err(format!("{file}: no table of operations"));
    }
    let event = |row: &Row| {
        let names = names(&package, row.cell(0));
        let content = without_links(row.cell(2));
        if names.is_empty() || content.is_empty() {
            return Err("an incomplete event".to_owned());
        }
        Ok(vec![Event { names, content }])
    };
    let events = all(file, text, &["Event", "When", "Content"], event)?;
    let header = ["Key", "Default", "Bounds", "Set by", "Change"];
    let settings = all(file, text, &header, |row| setting(row).map(|one| vec![one]))?;
    let grants = |first: &str| {
        let header = [first, "Allows", "Operations"];
        all(file, text, &header, |row| grant(&package, &operations, row))
    };
    let document = Document {
        permissions: grants("Permission")?,
        rights: grants("Right")?,
        callers: map.callers(module),
        purposes: purposes(&package, file, text)?,
        module: module.to_owned(),
        package,
        operations,
        events,
        settings,
    };
    only_signed_in(&document, &signed_in).map_err(|fault| format!("{file}: {fault}"))?;
    Ok(document)
}

#[path = "homes.rs"]
mod homes;
pub(crate) use homes::of as home;

#[cfg(test)]
#[path = "document_tests.rs"]
mod tests;
