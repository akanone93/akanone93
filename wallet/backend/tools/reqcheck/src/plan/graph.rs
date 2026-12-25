// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What each step needs, and whether the needs contain a circle.

use std::collections::{BTreeMap, BTreeSet};

use super::{Plan, Step, line};

/// The steps that each step waits for.
///
/// A package stands for all its steps, "gate of wave n" for every step of that wave. A
/// joining step waits for all other steps of its package and of the packages it joins.
#[must_use]
pub fn needs(plan: &Plan) -> BTreeMap<&str, BTreeSet<&str>> {
    let mut needs: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for step in &plan.steps {
        let package = plan.packages.iter().find(|p| p.id == step.package);
        let lines = package.map(|p| &p.lines);
        let mut own = BTreeSet::new();
        let starts = lines.map_or("", |l| line(l, "Starts after"));
        named(plan, step, starts, &mut own);
        let after = line(&step.lines, "After");
        if after.contains("all other steps") || step.lines.contains_key("Joining step") {
            let others = plan.steps.iter().filter(|s| s.package == step.package);
            own.extend(others.filter(|s| s.id != step.id).map(|s| s.id.as_str()));
        }
        named(plan, step, after, &mut own);
        if step.lines.contains_key("Joining step") {
            let joins = lines.map_or("", |l| line(l, "Joins with"));
            for target in words(joins) {
                let theirs = plan.steps.iter().filter(|s| s.package == target);
                let real = theirs.filter(|s| !s.lines.contains_key("Joining step"));
                own.extend(real.map(|s| s.id.as_str()));
            }
        }
        needs.insert(&step.id, own);
    }
    needs
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split([' ', ','])
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric()))
        .filter(|w| w.starts_with('W'))
}

fn named<'a>(plan: &'a Plan, step: &Step, text: &str, needs: &mut BTreeSet<&'a str>) {
    for word in words(text) {
        let all = plan
            .steps
            .iter()
            .filter(|s| s.package == word || s.id == word);
        needs.extend(all.filter(|s| s.id != step.id).map(|s| s.id.as_str()));
    }
    let gate = text
        .split_once("gate of wave ")
        .and_then(|(_, rest)| rest.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse::<u32>().ok());
    if let Some(wave) = gate {
        let all = plan.steps.iter().filter(|s| s.wave == wave);
        needs.extend(all.map(|s| s.id.as_str()));
    }
}

/// One circle among the needs, as a path that ends where it begins; none without one.
#[must_use]
pub fn circle(needs: &BTreeMap<&str, BTreeSet<&str>>) -> Option<Vec<String>> {
    let mut open: BTreeMap<&str, BTreeSet<&str>> = needs.clone();
    loop {
        let free: Vec<&str> = open
            .iter()
            .filter(|(_, n)| n.iter().all(|x| !open.contains_key(x)))
            .map(|(id, _)| *id)
            .collect();
        if free.is_empty() {
            break;
        }
        for id in free {
            open.remove(id);
        }
    }
    let mut at = *open.keys().next()?;
    let mut path: Vec<&str> = Vec::new();
    while !path.contains(&at) {
        path.push(at);
        at = open.get(at)?.iter().find(|x| open.contains_key(*x))?;
    }
    let from = path.iter().position(|x| *x == at)?;
    let mut circle: Vec<String> = path.get(from..)?.iter().map(|&s| s.to_owned()).collect();
    circle.push(at.to_owned());
    Some(circle)
}
