// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-20: sides of authors and reviewers, complete notes, rows that stay `WIP`.

use std::collections::{BTreeMap, BTreeSet};

use super::Finding;
use crate::docs::Documents;
use crate::notes::Note;
use crate::plan::{Plan, expand, line};
use crate::tree::Tree;

const CHECK: &str = "RC-20";
const SIDES: [&str; 8] = ["A", "B", "W", "R", "M", "T", "S", "N"];
/// Pairs of sides that one session never joins (build plan §4.1).
const APART: [(&str, &str); 7] = [
    ("A", "B"),
    ("A", "W"),
    ("A", "T"),
    ("B", "W"),
    ("B", "T"),
    ("W", "T"),
    ("R", "M"),
];
const SECTIONS: [&str; 8] = [
    "## Built",
    "## Proven",
    "## Rows that stay `WIP`",
    "## Rows of other steps that were touched",
    "## Breach analysis",
    "## Choices made while building",
    "## For the next session",
    "## Questions and requests",
];
const STATES: [&str; 4] = ["claimed", "open", "in review", "complete"];

pub(super) fn check(tree: &Tree, docs: &Documents, plan: &Plan, found: &mut Vec<Finding>) {
    let notes = Note::read_all(tree);
    for note in &notes {
        complete(note, found);
        side_of_package(note, plan, found);
    }
    both_sides(&notes, found);
    unfinished_rows(docs, &notes, found);
    closed_packages(docs, plan, &notes, found);
}

fn add(found: &mut Vec<Finding>, note: &Note, id: &str, reason: &str) {
    found.push(Finding::new(CHECK, &note.file, 0, id, reason));
}

/// The text without what stands in code marks.
fn outside_marks(text: &str) -> String {
    text.split('`').step_by(2).collect()
}

fn complete(note: &Note, found: &mut Vec<Finding>) {
    let step = note.steps.first().map_or("", String::as_str);
    for section in SECTIONS {
        if !note.text.lines().any(|l| l.trim_end() == section) {
            add(found, note, step, &format!("add the section {section}"));
        }
    }
    let open = |l: &str| {
        let l = outside_marks(l);
        l.split_once('<')
            .is_some_and(|(_, rest)| rest.contains('>'))
    };
    if note.text.lines().any(open) {
        add(found, note, step, "replace every text in angle brackets");
    }
    if !STATES.contains(&note.state.as_str()) {
        add(found, note, step, "set the state of the note");
    }
    if !SIDES.contains(&note.side.as_str()) {
        add(found, note, step, "name the side of the step");
    }
    if note.authors.is_empty() {
        add(found, note, step, "name the author sessions");
    }
    if !note.reviewer.is_empty() && note.authors.contains(&note.reviewer) {
        add(
            found,
            note,
            step,
            "name a reviewer who has not written the step",
        );
    }
}

fn side_of_package(note: &Note, plan: &Plan, found: &mut Vec<Finding>) {
    if plan.packages.is_empty() {
        return;
    }
    for step in &note.steps {
        let package = step.split_once('.').map_or(step.as_str(), |(p, _)| p);
        let side = plan
            .packages
            .iter()
            .find(|p| p.id == package)
            .map(|p| line(&p.lines, "Side"));
        match side {
            None => add(found, note, step, "name a step of the build plan"),
            Some(side) if side != note.side => {
                add(
                    found,
                    note,
                    step,
                    &format!("the package stands on side {side}"),
                );
            }
            Some(_) => {}
        }
    }
}

/// A helper's address is the same for every helper of a lead, so it names no one session.
fn names_one_session(name: &str) -> bool {
    !name.starts_with("sub-agent of")
}

fn both_sides(notes: &[Note], found: &mut Vec<Finding>) {
    let mut seen: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for note in notes {
        let all = note.authors.iter().chain(Some(&note.reviewer));
        for session in all.filter(|s| !s.is_empty() && names_one_session(s)) {
            let sides = seen.entry(session).or_default();
            let clash = sides.iter().find(|s| {
                APART
                    .iter()
                    .any(|(a, b)| (*a == note.side && b == *s) || (*b == note.side && a == *s))
            });
            if let Some(other) = clash {
                let reason = format!("this session stands on side {other} and side {}", note.side);
                add(found, note, session, &reason);
            }
            sides.insert(&note.side);
        }
    }
}

fn unfinished_rows(docs: &Documents, notes: &[Note], found: &mut Vec<Finding>) {
    let named: BTreeSet<String> = notes.iter().flat_map(|n| expand(&n.text)).collect();
    for row in docs.rows.iter().filter(|r| r.status == "WIP") {
        if !named.contains(&row.id) {
            let reason = "name the row in the note of its step, with the missing code";
            found.push(Finding::new(CHECK, &row.file, row.line, &row.id, reason));
        }
    }
}

/// When all steps of a package are merged, its rows are `DONE` or wait for wave 8.
fn closed_packages(docs: &Documents, plan: &Plan, notes: &[Note], found: &mut Vec<Finding>) {
    let merged: BTreeSet<&str> = notes
        .iter()
        .filter(|n| n.state == "complete")
        .flat_map(|n| n.steps.iter().map(String::as_str))
        .collect();
    for package in &plan.packages {
        let mut steps = plan
            .steps
            .iter()
            .filter(|s| s.package == package.id)
            .peekable();
        if steps.peek().is_none() || !steps.clone().all(|s| merged.contains(s.id.as_str())) {
            continue;
        }
        let rows: BTreeSet<String> = steps
            .flat_map(|s| expand(line(&s.lines, "Requirements")))
            .collect();
        let late = |id: &str| {
            let lines = notes.iter().flat_map(|n| n.text.lines());
            lines
                .into_iter()
                .any(|l| l.contains(id) && l.contains("W8-"))
        };
        for row in docs.rows.iter().filter(|r| rows.contains(&r.id)) {
            if row.status != "DONE" && row.status != "WITHDRAWN" && !late(&row.id) {
                let reason = "all steps of the package are merged; the row must be DONE";
                found.push(Finding::new(CHECK, &row.file, row.line, &row.id, reason));
            }
        }
    }
}
