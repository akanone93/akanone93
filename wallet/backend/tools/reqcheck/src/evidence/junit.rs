// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reader of `JUnit` XML, as far as names, commit and outcome go.

/// How a test ended; a later value outweighs an earlier one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    /// Ran and passed.
    Passed,
    /// Did not run, or needed a repeat.
    Skipped,
    /// Ran and failed.
    Failed,
}

/// One test case of a report.
#[derive(Debug, Clone)]
pub struct Case {
    /// Suite or binary.
    pub class: String,
    /// Name of the test.
    pub name: String,
    /// How it ended.
    pub outcome: Outcome,
}

pub(super) struct Report {
    pub(super) commit: Option<String>,
    pub(super) cases: Vec<Case>,
}

/// Reads a report; none if a tag is broken, not closed or closed in the wrong order.
pub(super) fn parse(xml: &str) -> Option<Report> {
    let mut report = Report {
        commit: None,
        cases: Vec::new(),
    };
    let mut open: Vec<String> = Vec::new();
    let mut roots = 0_usize;
    let mut rest = xml;
    while let Some((_, after)) = rest.split_once('<') {
        if let Some(body) = after.strip_prefix("!--") {
            rest = body.split_once("-->")?.1;
        } else if let Some(body) = after.strip_prefix("![CDATA[") {
            rest = body.split_once("]]>")?.1;
        } else {
            let (tag, tail) = split_tag(after)?;
            rest = tail;
            if tag.starts_with('?') || tag.starts_with('!') {
                continue;
            }
            if let Some(name) = tag.strip_prefix('/') {
                (open.pop()? == name.trim()).then_some(())?;
                continue;
            }
            let closed = tag.ends_with('/');
            let tag = tag.trim_end_matches('/');
            let name = tag.split_whitespace().next()?;
            if open.is_empty() {
                roots = roots.saturating_add(1);
            }
            element(name, tag, &mut report);
            if !closed {
                open.push(name.to_owned());
            }
        }
    }
    (open.is_empty() && roots == 1).then_some(report)
}

/// The text of a tag up to its `>`, which may stand inside a quoted value.
fn split_tag(text: &str) -> Option<(&str, &str)> {
    let mut quote = None;
    for (at, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            (None, '>') => return Some((text.get(..at)?, text.get(at.saturating_add(1)..)?)),
            _ => {}
        }
    }
    None
}

fn element(name: &str, tag: &str, report: &mut Report) {
    let mut set = |outcome| {
        if let Some(case) = report.cases.last_mut() {
            case.outcome = case.outcome.max(outcome);
        }
    };
    match name {
        "testsuites" | "testsuite" => {
            report.commit = attribute(tag, "commit").or(report.commit.take());
        }
        "property" if attribute(tag, "name").as_deref() == Some("commit") => {
            report.commit = attribute(tag, "value");
        }
        "testcase" => report.cases.push(Case {
            class: attribute(tag, "classname").unwrap_or_default(),
            name: attribute(tag, "name").unwrap_or_default(),
            outcome: Outcome::Passed,
        }),
        "failure" | "error" => set(Outcome::Failed),
        "skipped" | "flakyFailure" | "flakyError" => set(Outcome::Skipped),
        _ => {}
    }
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = format!(" {name}=\"");
    let tag = tag.replace(['\n', '\t', '\r'], " ");
    let value = tag.split_once(&start)?.1.split_once('"')?.0;
    Some(
        value
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&"),
    )
}
