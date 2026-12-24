// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The pages of `reach.md` §15, read from the document, so that the simulator runs each.

const DOCUMENT: &str = include_str!("../../../../../docs/modules/reach.md");

pub(crate) struct Entry {
    pub(crate) path: String,
    pub(crate) text: String,
    pub(crate) input: String,
    pub(crate) operations: Vec<String>,
    /// Written by the gateway from a content.
    pub(crate) secret: bool,
    /// Shows private data.
    pub(crate) private: bool,
}

fn quoted(cell: &str) -> Vec<String> {
    cell.split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

pub(crate) fn pages() -> Vec<Entry> {
    let section = DOCUMENT.split("## 15. USSD pages").nth(1).unwrap();
    let rows = section.lines().filter(|line| line.starts_with("| `"));
    let mut pages = Vec::new();
    for row in rows {
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        let [_, paths, text, input, operations, _, _] = cells.as_slice() else {
            panic!("a row of §15 has five columns: {row}");
        };
        for path in quoted(paths) {
            pages.push(Entry {
                path,
                text: (*text).to_owned(),
                input: (*input).to_owned(),
                operations: quoted(operations),
                secret: paths.contains('▲'),
                private: paths.contains('●'),
            });
        }
    }
    pages
}
