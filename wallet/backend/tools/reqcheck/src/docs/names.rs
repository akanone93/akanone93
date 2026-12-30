// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Definitions of operations, events, errors, settings, permissions and rights.

use super::Documents;
use super::table::{Table, ticked};

/// What a definition defines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// `package.VerbObject`.
    Operation,
    /// `package.pastTense`.
    Event,
    /// A `WLT-` code.
    Error,
    /// `package.camelCase`.
    Setting,
    /// `wallet.package.action`.
    Permission,
    /// A right of a company or shop.
    Right,
}

/// One defined name.
#[derive(Debug, Clone)]
pub struct Definition {
    /// Kind of the name.
    pub kind: Kind,
    /// Full name.
    pub name: String,
    /// The reason of an error; empty otherwise.
    pub reason: String,
    /// File of the definition.
    pub file: String,
    /// Line of the definition.
    pub line: usize,
}

const HEADERS: [(&[&str], Kind); 6] = [
    (&["Operation", "Caller"], Kind::Operation),
    (&["Event", "When", "Content"], Kind::Event),
    (&["Code", "Reason", "When"], Kind::Error),
    (&["Key", "Default", "Bounds"], Kind::Setting),
    (&["Permission", "Allows", "Operations"], Kind::Permission),
    (&["Right", "Allows", "Operations"], Kind::Right),
];

pub(super) fn collect(path: &str, table: &Table, docs: &mut Documents) {
    let Some((_, kind)) = HEADERS.iter().find(|(h, _)| table.starts(h)) else {
        return;
    };
    for (line, cells) in &table.rows {
        let Some(first) = cells.first() else { continue };
        let reason = cells.get(1).and_then(|c| ticked(c).next());
        let mut package = String::new();
        for name in ticked(first) {
            let full = match name.split_once('.') {
                Some((head, _)) => {
                    head.clone_into(&mut package);
                    name.to_owned()
                }
                None if package.is_empty() || *kind == Kind::Error => name.to_owned(),
                None => format!("{package}.{name}"),
            };
            docs.definitions.push(Definition {
                kind: *kind,
                name: full,
                reason: match kind {
                    Kind::Error => reason.unwrap_or_default().to_owned(),
                    _ => String::new(),
                },
                file: path.to_owned(),
                line: *line,
            });
        }
    }
}
