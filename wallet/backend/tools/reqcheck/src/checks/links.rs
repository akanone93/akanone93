// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! RC-09: every link leads to an existing file and heading.

use crate::tree::has_extension;
use std::collections::BTreeMap;

use super::Finding;
use crate::docs::DOCS;
use crate::docs::table::prose;
use crate::tree::Tree;

pub(super) fn check(tree: &Tree, found: &mut Vec<Finding>) {
    let mut anchors: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (path, text) in &tree.files {
        if !path.starts_with(DOCS) || !has_extension(path, "md") {
            continue;
        }
        for (line, content) in prose(text) {
            for target in targets(content) {
                if target.contains("://") || target.starts_with("mailto:") {
                    continue;
                }
                let (file, anchor) = target.split_once('#').unwrap_or((&target, ""));
                let to = resolve(path, file);
                let Some(to) = to.filter(|to| tree.exists(to)) else {
                    let reason = "link to a file that exists";
                    found.push(Finding::new("RC-09", path, line, &target, reason));
                    continue;
                };
                if anchor.is_empty() || !has_extension(&to, "md") {
                    continue;
                }
                let known = anchors
                    .entry(to.clone())
                    .or_insert_with(|| slugs(&tree.text(&to).unwrap_or_default()));
                if !known.iter().any(|a| a == anchor) {
                    let reason = "link to a heading that exists";
                    found.push(Finding::new("RC-09", path, line, &target, reason));
                }
            }
        }
    }
}

/// The targets of the links of one line, without those inside backticks.
fn targets(line: &str) -> Vec<String> {
    let visible: String = line.split('`').step_by(2).collect::<Vec<_>>().join("`");
    visible
        .split("](")
        .skip(1)
        .filter_map(|part| part.split_once(')'))
        .map(|(target, _)| target.to_owned())
        .collect()
}

/// The path from the root that a link of `from` means; none if it leaves the root.
fn resolve(from: &str, link: &str) -> Option<String> {
    if link.is_empty() {
        return Some(from.to_owned());
    }
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in link.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

/// The anchors of the headings of a markdown text.
fn slugs(text: &str) -> Vec<String> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut slugs = Vec::new();
    for (_, line) in prose(text) {
        let Some(title) = line.strip_prefix('#') else {
            continue;
        };
        let slug: String = title
            .trim_start_matches('#')
            .trim()
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
            .map(|c| if c == ' ' { '-' } else { c })
            .collect();
        let count = seen.entry(slug.clone()).or_default();
        slugs.push(match *count {
            0 => slug,
            n => format!("{slug}-{n}"),
        });
        *count = count.saturating_add(1);
    }
    slugs
}
