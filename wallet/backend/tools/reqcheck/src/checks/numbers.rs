// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-11: the numbers that the plan states are the counted ones (`DLV-003`).

use std::collections::{BTreeMap, BTreeSet};

use super::Finding;
use super::plan::CHECK;
use super::table_of::{all, at, marks};
use crate::docs::{Documents, Kind};
use crate::plan::{Plan, expand, line};
use crate::tree::Tree;

const PLAN: &str = "wallet/docs/build-plan.md";

pub(super) fn check(tree: &Tree, docs: &Documents, plan: &Plan, found: &mut Vec<Finding>) {
    if plan.steps.is_empty() {
        return;
    }
    totals(tree, docs, plan, found);
    tables(tree, docs, plan, found);
    steps(docs, plan, found);
}

/// The live requirement IDs that the steps of a selection name, and those with High risk.
fn rows<'a>(docs: &Documents, texts: impl Iterator<Item = &'a str>) -> (usize, usize) {
    let named: BTreeSet<String> = texts.flat_map(expand).collect();
    let live = docs.rows.iter().filter(|r| r.status != "WITHDRAWN");
    let mine: Vec<_> = live.filter(|r| named.contains(&r.id)).collect();
    let high = mine.iter().filter(|r| r.risk == "High").count();
    (mine.len(), high)
}

fn number(text: &str) -> Option<usize> {
    match text.trim() {
        "—" => Some(0),
        text => text.replace(',', "").parse().ok(),
    }
}

fn differs(found: &mut Vec<Finding>, place: (&str, usize), what: &str, stated: &str, real: usize) {
    if number(stated) != Some(real) {
        let reason = format!("the plan states {stated}, counted are {real}");
        found.push(Finding::new(CHECK, place.0, place.1, what, &reason));
    }
}

/// The table of totals in the build plan.
fn totals(tree: &Tree, docs: &Documents, plan: &Plan, found: &mut Vec<Finding>) {
    let count = |kind: &str| {
        let lines = plan.steps.iter().map(|s| line(&s.lines, kind));
        match kind {
            "Pages" => lines.map(|l| marks(l).len()).sum(),
            _ => lines.flat_map(marks).collect::<BTreeSet<_>>().len(),
        }
    };
    let operations = docs
        .definitions
        .iter()
        .filter(|d| d.kind == Kind::Operation)
        .count();
    let scenario = |letter: &str| {
        docs.scenarios
            .iter()
            .filter(|s| s.0.starts_with(letter))
            .count()
    };
    let real: BTreeMap<&str, Vec<usize>> = BTreeMap::from([
        (
            "Waves",
            vec![
                plan.packages
                    .iter()
                    .map(|p| p.wave)
                    .collect::<BTreeSet<_>>()
                    .len(),
            ],
        ),
        ("Packages", vec![plan.packages.len()]),
        ("Steps", vec![plan.steps.len()]),
        (
            "Requirements, with those of this file",
            vec![docs.rows.iter().filter(|r| r.status != "WITHDRAWN").count()],
        ),
        ("Operations", vec![operations]),
        ("Movement types", vec![count("Movement types")]),
        ("Page cards of portals and console", vec![count("Pages")]),
        ("Pages of the app", vec![count("App pages")]),
        (
            "Journeys, faults, load profiles",
            ["J-", "F-", "L-"].map(scenario).to_vec(),
        ),
    ]);
    for placed in all(tree, "build-plan.md") {
        for (row, cells) in &placed.table.rows {
            let Some(real) = real.get(at(cells, 0)) else {
                continue;
            };
            if !at(cells, 1).starts_with(|c: char| c.is_ascii_digit()) {
                continue;
            }
            let stated = at(cells, 1).split(", ");
            for (stated, real) in stated.zip(real) {
                differs(found, (PLAN, *row), at(cells, 0), stated, *real);
            }
        }
    }
}

/// The tables of waves, packages and sides.
fn tables(tree: &Tree, docs: &Documents, plan: &Plan, found: &mut Vec<Finding>) {
    for placed in all(tree, "build-plan.md") {
        let header = &placed.table.header;
        let column = |name: &str| header.iter().position(|h| h == name);
        let Some(steps_at) = column("Steps") else {
            continue;
        };
        for (row, cells) in &placed.table.rows {
            let first = at(cells, 0);
            let key = first
                .trim_start_matches('[')
                .split(']')
                .next()
                .unwrap_or_default();
            let mine = |p: &str, wave: u32, side: &str| match header.first().map(String::as_str) {
                Some("Package") => p == key,
                Some("Side") => side == key,
                _ => format!("W{wave}") == key,
            };
            let packages: BTreeSet<&str> = plan
                .packages
                .iter()
                .filter(|p| mine(&p.id, p.wave, line(&p.lines, "Side")))
                .map(|p| p.id.as_str())
                .collect();
            if packages.is_empty() {
                continue;
            }
            let steps = plan
                .steps
                .iter()
                .filter(|s| packages.contains(s.package.as_str()));
            let place = (PLAN, *row);
            differs(
                found,
                place,
                key,
                at(cells, steps_at),
                steps.clone().count(),
            );
            if let Some(i) = column("Rows").or_else(|| column("Requirements")) {
                let (all, _) = rows(docs, steps.map(|s| line(&s.lines, "Requirements")));
                differs(found, place, key, at(cells, i), all);
            }
            if let Some(i) =
                column("Packages").filter(|i| *i > 0 && header.first().is_some_and(|h| h != "Side"))
            {
                differs(found, place, key, at(cells, i), packages.len());
            }
        }
    }
}

/// "— 7 rows, 5 High" behind the requirements of each step.
fn steps(docs: &Documents, plan: &Plan, found: &mut Vec<Finding>) {
    for step in &plan.steps {
        let text = line(&step.lines, "Requirements");
        let Some((ids, stated)) = text.split_once('—') else {
            continue;
        };
        let (all, high) = rows(docs, std::iter::once(ids));
        let row = step.lines.get("Requirements").map_or(step.line, |l| l.0);
        let place = (step.file.as_str(), row);
        let mut words = stated.split_whitespace();
        differs(
            found,
            place,
            &step.id,
            words.next().unwrap_or_default(),
            all,
        );
        let stated_high = stated
            .split_once(", ")
            .and_then(|(_, h)| h.split_once(" High"));
        differs(
            found,
            place,
            &step.id,
            stated_high.map_or("0", |(n, _)| n),
            high,
        );
    }
}
