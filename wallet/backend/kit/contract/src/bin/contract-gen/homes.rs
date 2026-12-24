// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Interfaces that are no module of the module map: a part with its own interface, described
//! inside the document of a module.

use super::{Document, names};
use crate::access;
use crate::map::{Map, Neighbour};
use crate::tables::{rows, without_links};

/// Where the operations of such an interface stand.
#[derive(Debug)]
pub(crate) struct Home {
    /// Name of the `.proto` file.
    interface: &'static str,
    /// The module whose document describes it, and the only one that calls it.
    pub(crate) module: &'static str,
    /// The heading under which the table of its calls stands.
    heading: &'static str,
}

const HOMES: [Home; 1] = [Home {
    interface: "pin",
    module: "identity",
    heading: "### 4.3 The PIN service",
}];

const CALLS: [&str; 2] = ["Call", "What the service does and checks itself"];

/// The entry of an interface that has no document of its own.
pub(crate) fn of(interface: &str) -> Option<&'static Home> {
    HOMES.iter().find(|home| home.interface == interface)
}

/// The lines from the heading to the next one of the same or a higher level, on their own line
/// numbers.
fn section(text: &str, heading: &str) -> Option<String> {
    let level = heading.bytes().take_while(|byte| *byte == b'#').count();
    let mut lines = text.lines();
    let before = lines.by_ref().take_while(|line| *line != heading).count();
    if before == text.lines().count() {
        return None;
    }
    let ends = |line: &&str| {
        let own = line.bytes().take_while(|byte| *byte == b'#').count();
        own > 0 && own <= level
    };
    let mut found = "\n".repeat(before.saturating_add(1));
    for line in lines.take_while(|line| !ends(line)) {
        found.push_str(line);
        found.push('\n');
    }
    Some(found)
}

impl Home {
    /// Reads the calls of the interface. The table names no caller and no approval: only the
    /// module of the document calls, and each proof that a call needs is part of its request.
    pub(crate) fn read(&self, file: &str, text: &str, map: &Map) -> Result<Document, String> {
        let section =
            section(text, self.heading).ok_or(format!("{file}: no heading {}", self.heading))?;
        let caller = format!("`system` (`{}`)", self.module);
        let access = access::read(self.module, &caller, "`none`", false, map)?;
        let mut operations = Vec::new();
        for row in rows(file, &section, &CALLS)? {
            let names = names(self.interface, row.cell(0));
            if names.is_empty() {
                return Err(format!("{file}:{}: no operation in this row", row.line));
            }
            operations.extend(names.into_iter().map(|name| super::Operation {
                name,
                purpose: without_links(row.cell(1)),
                access: access.clone(),
            }));
        }
        if operations.is_empty() {
            return Err(format!("{file}: no table of calls"));
        }
        let full = |o: &super::Operation| format!("{}.{}", self.interface, o.name);
        Ok(Document {
            module: self.interface.to_owned(),
            package: self.interface.to_owned(),
            purposes: operations.iter().map(full).collect(),
            operations,
            events: Vec::new(),
            settings: Vec::new(),
            permissions: Vec::new(),
            rights: Vec::new(),
            callers: vec![Neighbour {
                module: self.module.to_owned(),
                only: None,
                reads: false,
                with_pass: false,
            }],
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{of, section};

    // Verifies: DLV-004.
    #[test]
    fn a_section_keeps_its_lines_and_ends_at_the_next_heading() {
        let text = "# A\n\n### B\nrow\n#### C\nmore\n## D\nother\n";
        assert_eq!(section(text, "### B").unwrap(), "\n\n\nrow\n#### C\nmore\n");
        assert_eq!(section(text, "### E"), None);
    }

    // Verifies: DLV-004.
    #[test]
    fn only_the_pin_service_has_no_document_of_its_own() {
        assert_eq!(of("pin").unwrap().module, "identity");
        assert!(of("identity").is_none());
    }
}
