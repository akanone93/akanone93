// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading the wave files.

use super::{Package, Plan, Step};
use crate::docs::table::prose;
use crate::tree::Tree;

const WAVES: &str = "wallet/docs/waves/w";

/// Reads every wave file of the tree.
#[must_use]
pub fn read(tree: &Tree) -> Plan {
    let mut plan = Plan::default();
    for (path, text) in &tree.files {
        let wave = path
            .strip_prefix(WAVES)
            .and_then(|p| p.strip_suffix(".md"))
            .and_then(|n| n.parse().ok());
        if let Some(wave) = wave {
            read_wave(&mut plan, path, wave, text);
        }
    }
    plan
}

fn read_wave(plan: &mut Plan, path: &str, wave: u32, text: &str) {
    let mut in_step = false;
    for (number, content) in prose(text) {
        if let Some(title) = content.strip_prefix("### ") {
            let id = title.split_whitespace().next().unwrap_or_default();
            plan.steps.push(Step {
                id: id.to_owned(),
                package: id.split_once('.').map_or(id, |(p, _)| p).to_owned(),
                wave,
                file: path.to_owned(),
                line: number,
                ..Step::default()
            });
            in_step = true;
        } else if let Some(title) = content.strip_prefix("## W") {
            let id = title.split_whitespace().next().unwrap_or_default();
            plan.packages.push(Package {
                id: format!("W{id}"),
                wave,
                file: path.to_owned(),
                line: number,
                ..Package::default()
            });
            in_step = false;
        } else if let Some((name, value)) = content
            .strip_prefix("- **")
            .and_then(|l| l.split_once(":**"))
        {
            let entry = (number, value.trim().to_owned());
            let lines = if in_step {
                plan.steps.last_mut().map(|s| &mut s.lines)
            } else {
                plan.packages.last_mut().map(|p| &mut p.lines)
            };
            if let Some(lines) = lines {
                lines.insert(name.to_owned(), entry);
            }
        }
    }
}

/// The IDs that a text names, with `AAA-001…007` standing for every number of the range.
#[must_use]
pub fn expand(text: &str) -> Vec<String> {
    let words = text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '…'));
    let mut ids = Vec::new();
    for word in words {
        let (first, last) = word.split_once('…').unwrap_or((word, ""));
        let Some((prefix, number)) = first.split_once('-') else {
            continue;
        };
        let upper = !prefix.is_empty() && prefix.bytes().all(|b| b.is_ascii_uppercase());
        let Ok(from) = number.parse::<u32>() else {
            continue;
        };
        if !upper {
            continue;
        }
        let last = last.rsplit('-').next().unwrap_or_default();
        let to = last.parse::<u32>().unwrap_or(from);
        for n in from..=to {
            ids.push(format!("{prefix}-{n:0width$}", width = number.len()));
        }
    }
    ids
}
