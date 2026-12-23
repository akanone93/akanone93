// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Finished, claimed, free and waiting steps (`DLV-003`).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};

use super::{Plan, Step, needs};
use crate::notes::Note;
use crate::tree::Tree;

const WORKLOG: &str = "wallet/WORKLOG.md";

/// Where a step stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Its note says `complete`.
    Finished,
    /// A note or a branch of its name exists.
    Claimed(String),
    /// Everything it needs is finished and its gate is closed.
    Free,
    /// Something is missing; the text says what.
    Waiting(String),
}

/// Whether the work log holds a line that says the gate of this wave is closed.
fn closed(tree: &Tree, wave: u32) -> bool {
    let gate = format!("Gate of wave {wave} closed");
    tree.files.get(WORKLOG).is_some_and(|t| t.contains(&gate))
}

/// The state of every step, in the order of the plan.
#[must_use]
fn states<'a>(tree: &Tree, plan: &'a Plan, branches: &[String]) -> Vec<(&'a Step, State)> {
    let notes = Note::read_all(tree);
    let done: BTreeSet<&str> = notes
        .iter()
        .filter(|n| n.state == "complete")
        .flat_map(|n| n.steps.iter().map(String::as_str))
        .collect();
    let needs = needs(plan);
    let state = |step: &Step| {
        let id = step.id.as_str();
        if done.contains(id) {
            return State::Finished;
        }
        if let Some(note) = notes.iter().find(|n| n.steps.iter().any(|s| s == id)) {
            return State::Claimed(note.state.clone());
        }
        let branch = format!("feat/{}", id.to_lowercase().replace('.', "-"));
        if branches.iter().any(|b| b.ends_with(&branch)) {
            return State::Claimed(branch);
        }
        let missing: Vec<&str> = needs
            .get(id)
            .into_iter()
            .flatten()
            .copied()
            .filter(|n| !done.contains(n))
            .collect();
        let gate = step.wave.checked_sub(2).filter(|w| !closed(tree, *w));
        let mut waits: Vec<String> = gate
            .map(|w| format!("the gate of wave {w}"))
            .into_iter()
            .collect();
        waits.extend(missing.iter().take(3).map(|&m| m.to_owned()));
        if missing.len() > 3 {
            waits.push(format!("{} more steps", missing.len().saturating_sub(3)));
        }
        if waits.is_empty() {
            State::Free
        } else {
            State::Waiting(waits.join(", "))
        }
    };
    plan.steps.iter().map(|s| (s, state(s))).collect()
}

/// Writes one line for each step, free steps first that most others wait for, and totals.
///
/// # Errors
/// Refuses nothing itself; passes on a failed write.
pub fn report(
    out: &mut dyn Write,
    tree: &Tree,
    plan: &Plan,
    branches: &[String],
) -> io::Result<()> {
    let needs = needs(plan);
    let mut waiters: BTreeMap<&str, usize> = BTreeMap::new();
    for need in needs.values().flatten() {
        let count = waiters.entry(need).or_default();
        *count = count.saturating_add(1);
    }
    let mut states = states(tree, plan, branches);
    states.sort_by_key(|(step, state)| {
        let rank = waiters.get(step.id.as_str()).copied().unwrap_or(0);
        (
            *state != State::Free,
            std::cmp::Reverse(if *state == State::Free { rank } else { 0 }),
        )
    });
    let mut totals = [0_usize; 4];
    for (step, state) in &states {
        let (at, text) = match state {
            State::Finished => (0, "finished".to_owned()),
            State::Claimed(by) => (1, format!("claimed ({by})")),
            State::Free => (2, "free".to_owned()),
            State::Waiting(what) => (3, format!("waiting for {what}")),
        };
        if let Some(total) = totals.get_mut(at) {
            *total = total.saturating_add(1);
        }
        writeln!(out, "{} {text}", step.id)?;
    }
    let [finished, claimed, free, waiting] = totals;
    writeln!(
        out,
        "steps {}: finished {finished}, claimed {claimed}, free {free}, waiting {waiting}",
        states.len()
    )
}
