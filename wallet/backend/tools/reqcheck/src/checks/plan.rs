// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-11: every part of the specification belongs to exactly one step (`DLV-001`), the
//! needs contain no circle and no later wave (`DLV-002`).

use std::collections::{BTreeMap, BTreeSet};

use super::Finding;
use super::table_of::{all, at, marks};
use crate::docs::{Documents, Kind};
use crate::plan::{Plan, Step, circle, expand, line, needs};
use crate::tree::Tree;

pub(super) const CHECK: &str = "RC-11";

/// A thing that must stand in one line of one step.
struct Item {
    kind: &'static str,
    name: String,
    file: String,
    line: usize,
}

pub(super) fn check(tree: &Tree, docs: &Documents, plan: &Plan, found: &mut Vec<Finding>) {
    if plan.steps.is_empty() {
        return;
    }
    let taken = taken(plan);
    for item in universe(tree, docs) {
        let steps = taken.get(&(item.kind, item.name.clone()));
        let reason = match steps.map(Vec::as_slice) {
            None | Some([]) => format!("name it in the line {} of one step", item.kind),
            Some([_]) => continue,
            Some(many) => {
                let ids: Vec<&str> = many.iter().map(|s| s.id.as_str()).collect();
                format!("leave it in one step only; it stands in {}", ids.join(", "))
            }
        };
        found.push(Finding::new(
            CHECK, &item.file, item.line, &item.name, &reason,
        ));
    }
    order(plan, found);
}

/// What each step names, by the line that names it.
fn taken(plan: &Plan) -> BTreeMap<(&'static str, String), Vec<&Step>> {
    const LINES: [&str; 9] = [
        "Requirements",
        "Operations",
        "Movement types",
        "Part",
        "Pages",
        "App pages",
        "Program",
        "Country pack",
        "Intruders",
    ];
    let mut taken: BTreeMap<(&str, String), Vec<&Step>> = BTreeMap::new();
    for step in &plan.steps {
        for kind in LINES.into_iter().chain(["Proves"]) {
            let text = line(&step.lines, kind);
            let mut names = match kind {
                "Requirements" | "Proves" => expand(text),
                "Pages" => expand(&marks(text).join(" ")),
                _ => marks(text),
            };
            if kind == "Intruders" {
                if text.contains("`business` (edge)") {
                    names.retain(|n| n != "business");
                    names.push("business (edge)".to_owned());
                }
                let unmarked = ["PIN service", "a connector program", "watch"];
                names.extend(
                    unmarked
                        .iter()
                        .filter(|p| text.contains(**p))
                        .map(|p| (*p).to_owned()),
                );
            }
            names.sort();
            names.dedup();
            for name in names {
                taken.entry((kind, name)).or_default().push(step);
            }
        }
    }
    taken
}

fn universe(tree: &Tree, docs: &Documents) -> Vec<Item> {
    let mut items = Vec::new();
    let mut add = |kind, name: &str, file: &str, line| {
        items.push(Item {
            kind,
            name: name.to_owned(),
            file: file.to_owned(),
            line,
        });
    };
    for row in docs.rows.iter().filter(|r| r.status != "WITHDRAWN") {
        add("Requirements", &row.id, &row.file, row.line);
    }
    for d in docs
        .definitions
        .iter()
        .filter(|d| d.kind == Kind::Operation)
    {
        add("Operations", &d.name, &d.file, d.line);
    }
    for (id, file, line) in &docs.scenarios {
        if !id.starts_with("N-") {
            add("Proves", id, file, *line);
        }
    }
    for (kind, name, file, line) in listed(tree) {
        add(kind, &name, &file, line);
    }
    items
}

/// The things that the documents list in tables and headings of their own.
fn listed(tree: &Tree) -> Vec<(&'static str, String, String, usize)> {
    let mut items = Vec::new();
    for placed in all(tree, "") {
        let (file, table) = (&placed.file, &placed.table);
        let name = file.rsplit('/').next().unwrap_or_default();
        let (kind, column) = if name == "movement.md" && table.starts(&["Type", "Flow"]) {
            ("Movement types", 0)
        } else if name == "architecture.md" && table.starts(&["Zone", "Part"]) {
            ("Part", 1)
        } else if name == "connectors.md" && table.starts(&["Name", "Types", "Outside"]) {
            ("Program", 0)
        } else if table.starts(&["Plugin / page"]) {
            ("App pages", 0)
        } else if name == "breach-analysis.md" && table.starts(&["Taken"]) {
            ("Intruders", 0)
        } else {
            continue;
        };
        for (line, cells) in &table.rows {
            let cell = at(cells, column);
            // `a`, `b` / page extends pages that stand in their own rows.
            if kind == "App pages" && cell.split('/').next().is_some_and(|p| p.contains(',')) {
                continue;
            }
            let mut names = marks(cell);
            if kind == "App pages" && names.len() > 1 {
                let plugin = names.remove(0);
                names = names.iter().map(|p| format!("{plugin}/{p}")).collect();
            }
            if kind == "Intruders" {
                names = program(table.section.as_str(), cell, names);
            }
            items.extend(names.into_iter().map(|n| (kind, n, file.clone(), *line)));
        }
    }
    items.extend(headed(tree));
    items
}

/// The program that a row of the breach analysis names, if it names one.
fn program(section: &str, cell: &str, names: Vec<String>) -> Vec<String> {
    match cell {
        "PIN service" => vec![cell.to_owned()],
        "Connector program" => vec!["a connector program".to_owned()],
        "Watch" => vec!["watch".to_owned()],
        "`business`" if section.starts_with("Edge") => vec!["business (edge)".to_owned()],
        _ if section.starts_with("Outside") || section.starts_with("People") => Vec::new(),
        _ => names,
    }
}

/// Page cards and country packs.
fn headed(tree: &Tree) -> Vec<(&'static str, String, String, usize)> {
    let mut items = Vec::new();
    for (path, text) in &tree.files {
        let country = path
            .strip_prefix("wallet/docs/countries/")
            .and_then(|p| p.strip_suffix(".md"))
            .filter(|p| *p != "README");
        if let Some(code) = country {
            items.push(("Country pack", code.to_owned(), path.clone(), 1));
        }
        if !path.starts_with("wallet/docs/ui/pages/") {
            continue;
        }
        for (number, content) in (1..).zip(text.lines()) {
            let card = content
                .strip_prefix("### ")
                .and_then(|c| c.split(' ').next());
            if let Some(card) = card.filter(|c| !expand(c).is_empty()) {
                items.push(("Pages", card.to_owned(), path.clone(), number));
            }
        }
    }
    items
}

/// Circles, packages of later waves and joining steps.
fn order(plan: &Plan, found: &mut Vec<Finding>) {
    if let Some(path) = circle(&needs(plan)) {
        let first = path.first().map_or("", String::as_str);
        let step = plan.steps.iter().find(|s| s.id == first);
        let (file, line) = step.map_or(("", 0), |s| (s.file.as_str(), s.line));
        let reason = format!("break the circle {}", path.join(" > "));
        found.push(Finding::new(CHECK, file, line, first, &reason));
    }
    let waves: BTreeMap<&str, u32> = plan
        .packages
        .iter()
        .map(|p| (p.id.as_str(), p.wave))
        .collect();
    for package in &plan.packages {
        let texts = ["Starts after", "Joins with"].map(|n| line(&package.lines, n));
        let later: BTreeSet<&str> = texts
            .iter()
            .flat_map(|t| t.split([' ', ',']))
            .filter(|w| {
                let id = w.split('.').next().unwrap_or_default();
                waves.get(id).is_some_and(|wave| *wave > package.wave)
            })
            .collect();
        let mut add = |reason: &str| {
            found.push(Finding::new(
                CHECK,
                &package.file,
                package.line,
                &package.id,
                reason,
            ));
        };
        for word in later {
            add(&format!("do not need {word} of a later wave"));
        }
        let joins = line(&package.lines, "Joins with");
        let joining = plan
            .steps
            .iter()
            .any(|s| s.package == package.id && s.lines.contains_key("Joining step"));
        if joins.starts_with('W') && !joining {
            add("give the package a joining step (DLV-015)");
        }
    }
}
