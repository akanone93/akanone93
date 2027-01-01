// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who begins a task of its own takes the work in hand along: without it, everything
//! that the task asks another module is refused before it is sent.
#![allow(
    clippy::unwrap_used,
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "the test reads the source of modules and programs"
)]

use std::path::Path;

/// Files whose tasks ask no other module for the work in hand: `connectors` talks to the
/// systems outside, for calls that it has recorded before, and two samples ask nobody.
const OTHERWISE: &[&str] = &[
    "modules/connectors/src/module.rs",
    "modules/connectors/src/send.rs",
    "parts/connector-sample/src/server.rs",
    "parts/sample/src/main.rs",
];
/// What a task begins with that takes the work in hand along.
const ALONG: &[&str] = &[
    "spawn(P::beside(",
    "spawn(OnWork::taken_along(",
    "let run = move || handle.block_on(held.during(",
];

/// The lines that begin a task without handing the work on.
fn alone(text: &str) -> Vec<&str> {
    let code = text.lines().filter(|l| !l.trim_start().starts_with("//"));
    let along = |line: &str| ALONG.iter().any(|begin| line.contains(begin));
    let mut before = "";
    let mut found = Vec::new();
    for line in code {
        let begun = line.contains("spawn(") || line.contains("spawn_blocking(");
        if begun && !along(line) && !along(before) {
            found.push(line);
        }
        before = line;
    }
    found
}

/// The lines of a source that break a rule.
type Faults = fn(&str) -> Vec<&str>;

fn walk(folder: &Path, root: &Path, faults: Faults, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.strip_prefix(root).unwrap().to_str().unwrap();
        if path.is_dir() {
            walk(&path, root, faults, found);
        } else if path.extension().is_some_and(|end| end == "rs") && !OTHERWISE.contains(&name) {
            let text = std::fs::read_to_string(&path).unwrap();
            found.extend(faults(&text).iter().map(|line| format!("{name}: {line}")));
        }
    }
}

/// What breaks the rule in the source of every module and program.
fn everywhere(faults: Faults) -> Vec<String> {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut found = Vec::new();
    for kind in ["modules", "parts"] {
        for member in std::fs::read_dir(root.join(kind)).unwrap() {
            let source = member.unwrap().path().join("src");
            if source.is_dir() {
                walk(&source, root, faults, &mut found);
            }
        }
    }
    found
}

/// Rounds of work in which one step that fails holds back all steps after it.
fn held_back(text: &str) -> Vec<&str> {
    let step = |line: &&str| {
        let line = line.trim();
        line.starts_with("self.")
            && line.contains("ctx") | line.contains("(context")
            && line.contains(".await")
            && line.ends_with("?;")
    };
    let lines: Vec<&str> = text.lines().collect();
    let rounds = lines.windows(4).filter(|four| four.iter().all(step));
    rounds.filter_map(|four| four.first().copied()).collect()
}

#[test]
fn a_round_that_stops_at_its_first_fault_is_found() {
    let round = "self.a(ctx).await?;\nself.b(ctx, 1).await?;\n".repeat(2);
    assert_eq!(held_back(&round).len(), 1);
    let noted = round.replace("self.a(ctx).await?;", "round.note(self.a(ctx).await);");
    assert_eq!(held_back(&noted), [""; 0]);
}

// Verifies: ARC-088.
#[test]
fn no_task_begins_without_the_work_in_hand() {
    assert_eq!(
        alone("a.spawn(async move {});"),
        ["a.spawn(async move {});"]
    );
    assert_eq!(alone("// spawn(\na.spawn(P::beside(x));"), [""; 0]);
    assert_eq!(everywhere(alone), [""; 0]);
}

// Verifies: ARC-107.
#[test]
fn no_step_of_a_round_holds_back_the_steps_after_it() {
    assert_eq!(everywhere(held_back), [""; 0]);
}
