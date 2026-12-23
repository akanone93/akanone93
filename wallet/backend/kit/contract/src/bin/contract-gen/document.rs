// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the file of a module says about its interface.

use kit_contract::{Approval, Caller};

use crate::tables::{Row, cells, parts, rows, terms, without_links};

/// One kind of caller of an operation, as the document names it.
#[derive(Clone, Debug)]
pub(crate) struct Access {
    pub(crate) caller: Caller,
    /// The only modules that may call; empty for no limit.
    pub(crate) only: Vec<String>,
    /// A condition in words, which only the module can check.
    pub(crate) condition: Option<String>,
    pub(crate) needs: Vec<Approval>,
}

#[derive(Debug)]
pub(crate) struct Operation {
    /// Name without the package.
    pub(crate) name: String,
    pub(crate) purpose: String,
    pub(crate) access: Vec<Access>,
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

/// A module that may call this one, with the limit that the module map states.
#[derive(Debug)]
pub(crate) struct Neighbour {
    pub(crate) module: String,
    pub(crate) only: Option<String>,
}

#[derive(Debug)]
pub(crate) struct Document {
    pub(crate) module: String,
    pub(crate) package: String,
    pub(crate) operations: Vec<Operation>,
    /// Names of the events without the package.
    pub(crate) events: Vec<String>,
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

fn approval(term: &str) -> Option<Vec<Approval>> {
    if term == "approve+" {
        return Some(vec![Approval::ApprovePlus]);
    }
    let word = |word| match word {
        "none" => Some(Approval::None),
        "session" => Some(Approval::Session),
        "approve" => Some(Approval::Approve),
        "permission" => Some(Approval::Permission),
        "four-eyes" => Some(Approval::FourEyes),
        "reason" => Some(Approval::Reason),
        _ => None,
    };
    term.split('+').map(word).collect()
}

/// Which of the approvals of a row belong to a caller. The words of staff and of customers
/// differ, and a program never approves. Several words for one kind of caller are refused,
/// because the row does not say which of them counts when.
fn needs(caller: Caller, all: &[Vec<Approval>]) -> Result<Vec<Approval>, String> {
    let of_staff = |set: &&Vec<Approval>| {
        let words = [Approval::Permission, Approval::FourEyes, Approval::Reason];
        set.iter().any(|word| words.contains(word))
    };
    let of_nobody = |set: &&Vec<Approval>| set.as_slice() == [Approval::None];
    let own: Vec<&Vec<Approval>> = match caller {
        Caller::System | Caller::Connector => return Ok(vec![Approval::None]),
        Caller::Staff => all.iter().filter(of_staff).collect(),
        _ => all
            .iter()
            .filter(|s| !of_staff(s) && !of_nobody(s))
            .collect(),
    };
    match own.as_slice() {
        [] if all.iter().any(|set| of_nobody(&set)) => Ok(vec![Approval::None]),
        [] => Err(format!("no approval for the caller {}", caller.word())),
        [one] => Ok((*one).clone()),
        _ => Err(format!(
            "several approvals for the caller {}",
            caller.word()
        )),
    }
}

fn access(callers: &str, approvals: &str) -> Result<Vec<Access>, String> {
    let all: Vec<Vec<Approval>> = terms(approvals)
        .iter()
        .map(|term| approval(term).ok_or(format!("unknown approval {term}")))
        .collect::<Result<_, _>>()?;
    let mut found = Vec::new();
    for part in parts(callers) {
        let word = terms(&part).into_iter().next();
        let caller = word.and_then(|word| Caller::named(&word));
        let caller = caller.ok_or(format!("unknown caller {part}"))?;
        let note = part
            .split_once('(')
            .and_then(|(_, rest)| rest.strip_suffix(')'));
        let listed = |note: &&str| {
            note.split('`')
                .step_by(2)
                .all(|gap| gap.trim_matches([',', ' ']).is_empty())
        };
        found.push(Access {
            caller,
            only: note.filter(listed).map_or_else(Vec::new, terms),
            condition: note.filter(|n| !listed(n)).map(without_links),
            needs: needs(caller, &all)?,
        });
    }
    Ok(found)
}

fn operations(package: &str, row: &Row) -> Result<Vec<Operation>, String> {
    let access = access(row.cell(1), row.cell(3))?;
    let names = names(package, row.cell(0));
    if names.is_empty() {
        return Err("no operation in this row".to_owned());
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

fn grant(package: &str, known: &[Operation], row: &Row) -> Result<Vec<Grant>, String> {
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

/// The row of a module in the module map: module, package and what it may call.
fn mapped(line: &str) -> Option<(String, String, String)> {
    let columns = cells(line)?;
    let (_, path) = columns.first()?.split_once("](modules/")?;
    let package = terms(columns.get(2)?).into_iter().next()?;
    let calls = columns.get(columns.len().checked_sub(2)?)?;
    Some((
        path.strip_suffix(".md)")?.to_owned(),
        package,
        calls.clone(),
    ))
}

fn neighbours(module: &str, map: &str) -> Vec<Neighbour> {
    let mut found = Vec::new();
    for (caller, _, calls) in map.lines().filter_map(mapped) {
        let own = parts(&calls).into_iter().find_map(|part| {
            let (name, note) = part.split_once(" (").unwrap_or((&part, ""));
            (name == module).then(|| note.trim_end_matches(')').to_owned())
        });
        let every = calls
            .starts_with("every module of the cell")
            .then(|| calls.clone());
        if let Some(note) = own.or(every)
            && caller != module
        {
            let only = (!note.is_empty()).then(|| without_links(&note));
            found.push(Neighbour {
                module: caller,
                only,
            });
        }
    }
    found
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

/// Reads the document of a module. Whatever cannot be read for certain is refused with file
/// and line.
pub(crate) fn read(module: &str, file: &str, text: &str, map: &str) -> Result<Document, String> {
    let package = map
        .lines()
        .filter_map(mapped)
        .find_map(|(name, package, _)| (name == module).then_some(package))
        .ok_or(format!("docs/module-map.md: no package of {module}"))?;
    let header = ["Operation", "Caller", "Purpose", "Approval"];
    let operations = all(file, text, &header, |row| operations(&package, row))?;
    if operations.is_empty() {
        return Err(format!("{file}: no table of operations"));
    }
    let header = ["Event", "When", "Content"];
    let events = all(file, text, &header, |row| Ok(names(&package, row.cell(0))))?;
    let header = ["Key", "Default", "Bounds", "Set by", "Change"];
    let settings = all(file, text, &header, |row| setting(row).map(|one| vec![one]))?;
    let grants = |first: &str| {
        let header = [first, "Allows", "Operations"];
        all(file, text, &header, |row| grant(&package, &operations, row))
    };
    Ok(Document {
        permissions: grants("Permission")?,
        rights: grants("Right")?,
        callers: neighbours(module, map),
        module: module.to_owned(),
        package,
        operations,
        events,
        settings,
    })
}

#[cfg(test)]
#[path = "document_tests.rs"]
mod tests;
