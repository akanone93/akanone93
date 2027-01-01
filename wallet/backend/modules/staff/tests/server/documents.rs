// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of STF-027: `staff.action` and `staff.known_right` against the permission tables of
//! the module documents and against the operations that the programs declare for the caller
//! `staff`. Every difference has a name, stands in `differences.txt` and is added nowhere.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::world::World;

/// Names of rights or operations.
type Names = BTreeSet<String>;

/// What the permission tables say.
#[derive(Default)]
struct Tables {
    rights: Names,
    /// Operation to the rights that open it.
    opens: BTreeMap<String, Names>,
    /// Operation to the rights that only sign it.
    signs: BTreeMap<String, Names>,
    /// Operations open to every person who is signed in.
    everybody: Names,
}

fn backticked(cell: &str) -> impl Iterator<Item = &str> {
    cell.split('`').skip(1).step_by(2)
}

/// The operations of a cell; a name without a module keeps that of the one before.
fn operations(cell: &str) -> Vec<String> {
    let mut module = "";
    let mut found = Vec::new();
    for name in backticked(cell) {
        let (prefix, operation) = name.split_once('.').unwrap_or((module, name));
        if operation.starts_with(|c: char| c.is_ascii_uppercase())
            && operation.chars().all(|c| c.is_ascii_alphabetic())
        {
            module = prefix;
            found.push(format!("{prefix}.{operation}"));
        }
    }
    found
}

/// The rows of the tables of a section, cut into cells, with the head of their table.
fn rows<'a>(document: &'a str, section: &str) -> Vec<(Vec<&'a str>, Vec<&'a str>)> {
    let mut inside = false;
    let mut head: Option<Vec<&str>> = None;
    let mut found = Vec::new();
    for line in document.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            inside = title.ends_with(section);
        }
        if !line.starts_with('|') {
            head = None;
        } else if inside && !line.starts_with("|---") {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            match &head {
                Some(head) => found.push((head.clone(), cells)),
                None => head = Some(cells),
            }
        }
    }
    found
}

fn column<'a>(row: &(Vec<&str>, Vec<&'a str>), name: &str) -> Option<&'a str> {
    let place = row.0.iter().position(|title| *title == name)?;
    row.1.get(place).copied()
}

fn documents() -> Vec<String> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/modules");
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect()
}

fn tables(documents: &[String]) -> Tables {
    let mut tables = Tables::default();
    let rows = documents
        .iter()
        .flat_map(|document| rows(document, "Permissions"));
    for row in rows {
        let (Some(named), Some(cell)) = (column(&row, "Permission"), column(&row, "Operations"))
        else {
            continue;
        };
        let rights: Vec<&str> = backticked(named)
            .filter(|n| n.starts_with("wallet."))
            .collect();
        if rights.is_empty() {
            assert!(named.starts_with("Every person "), "{named}");
            tables.everybody.extend(operations(cell));
            continue;
        }
        let into = if cell.starts_with("Signs ") {
            &mut tables.signs
        } else {
            &mut tables.opens
        };
        for operation in operations(cell) {
            let holders = into.entry(operation).or_default();
            holders.extend(rights.iter().map(|&right| right.to_owned()));
        }
        tables
            .rights
            .extend(rights.iter().map(|&right| right.to_owned()));
    }
    tables
}

/// The text between `from` and the next `to`.
fn between<'a>(text: &'a str, from: &str, to: &str) -> Option<&'a str> {
    text.split_once(from)?.1.split_once(to).map(|cut| cut.0)
}

/// The operations of the caller `staff` with the rights that open them: from the programs of
/// the modules that are built, and from the operation tables of the others, which name no
/// right.
fn declared(documents: &[String]) -> BTreeMap<String, Option<Names>> {
    let mut found = BTreeMap::new();
    for row in documents
        .iter()
        .flat_map(|document| rows(document, "Operations"))
    {
        let (Some(names), Some(caller)) = (column(&row, "Operation"), column(&row, "Caller"))
        else {
            continue;
        };
        if backticked(caller).any(|caller| caller == "staff") {
            found.extend(operations(names).into_iter().map(|name| (name, None)));
        }
    }
    let modules = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for entry in std::fs::read_dir(modules).unwrap() {
        let program = entry.unwrap().path().join("src/interface/operations.rs");
        let Ok(program) = std::fs::read_to_string(program) else {
            continue;
        };
        for operation in program.split("pub(super) const ").skip(1) {
            let name = between(operation, "full_name: \"", "\"").unwrap();
            let rights = between(operation, "permissions: &[", "]").unwrap();
            let rights = rights.split('"').skip(1).step_by(2);
            let rights = rights.filter(|right| right.starts_with("wallet."));
            if operation.contains("Caller::Staff,") {
                found.insert(name.to_owned(), Some(rights.map(str::to_owned).collect()));
            } else {
                found.remove(name);
            }
        }
    }
    found
}

fn listed(world: &World, query: &str) -> Vec<String> {
    let all = world.db.ask(query);
    all.split(';').map(str::to_owned).collect()
}

/// Differences between the known rights and the actions of the database and the tables.
fn of_the_database(world: &World, tables: &Tables, found: &mut Names) {
    let known: Names = listed(world, "SELECT string_agg(name, ';') FROM staff.known_right")
        .into_iter()
        .collect();
    for right in tables.rights.difference(&known) {
        found.insert(format!("right of a table, not known: {right}"));
    }
    for right in known.difference(&tables.rights) {
        found.insert(format!("known right in no table: {right}"));
    }
    let actions = "SELECT string_agg(op || ' ' || array_to_string(preparers, ',') || ' ' || \
                   array_to_string(signers, ','), ';') FROM staff.action";
    let none = Names::new();
    for action in listed(world, actions) {
        let [op, preparers, signers] = action.split(' ').collect::<Vec<_>>().try_into().unwrap();
        let opens = tables.opens.get(op).unwrap_or(&none);
        let signs = tables.signs.get(op).unwrap_or(&none);
        let named: Names = opens.union(signs).cloned().collect();
        for right in preparers.split(',').filter(|right| !named.contains(*right)) {
            found.insert(format!("{op}: {right} prepares and no table names it so"));
        }
        for right in signers.split(',').filter(|right| !named.contains(*right)) {
            found.insert(format!("{op}: {right} signs and no table names it so"));
        }
        let counted: Names = preparers
            .split(',')
            .chain(signers.split(','))
            .map(str::to_owned)
            .collect();
        for right in named.difference(&counted) {
            found.insert(format!("{op}: {right} names it and staff.action does not"));
        }
    }
}

/// Differences between the operations of the caller `staff` and the tables.
fn of_the_programs(documents: &[String], tables: &Tables, found: &mut Names) {
    let declared = declared(documents);
    let in_programs = declared.values().filter(|rights| rights.is_some()).count();
    // Every module has its operations by now; those of the watch stand in its document alone.
    assert!(in_programs > 500 && declared.len() > in_programs);
    for (name, rights) in declared {
        if tables.everybody.contains(&name) {
            continue;
        }
        let opens = tables.opens.get(&name).cloned().unwrap_or_default();
        if opens.is_empty() && !tables.signs.contains_key(&name) {
            found.insert(format!("{name}: no right names it, refused to everybody"));
        }
        let Some(rights) = rights else {
            continue;
        };
        // A right whose row says "Signs" names the operation, too.
        let signs = tables.signs.get(&name).cloned().unwrap_or_default();
        let named: Names = opens.union(&signs).cloned().collect();
        for right in rights.difference(&named) {
            found.insert(format!(
                "{name}: the program opens to {right}, no table does"
            ));
        }
        for right in opens.difference(&rights) {
            found.insert(format!("{name}: a table opens to {right}, the program not"));
        }
    }
}

// Verifies: STF-027.
// Example: STF-027/a.
#[tokio::test]
async fn the_tables_of_the_documents_the_database_and_the_programs_agree_but_for_the_list() {
    let world = World::new().await;
    let documents = documents();
    let tables = tables(&documents);
    assert!(tables.rights.len() > 100, "{}", tables.rights.len());
    let mut found = Names::new();
    of_the_database(&world, &tables, &mut found);
    of_the_programs(&documents, &tables, &mut found);
    let list = include_str!("differences.txt");
    let list: Names = list
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(str::to_owned)
        .collect();
    let new: Vec<_> = found.difference(&list).collect();
    let gone: Vec<_> = list.difference(&found).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "new: {new:#?}\ngone: {gone:#?}"
    );
}
