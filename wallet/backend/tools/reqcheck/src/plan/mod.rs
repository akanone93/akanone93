// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The build plan: packages and steps as the wave files state them.

mod graph;
mod parse;
mod run;
mod state;

use std::collections::BTreeMap;

pub use graph::{circle, needs};
pub use parse::{expand, read};
pub use run::run;
pub use state::{State, report};

/// Lines of a package or step by their name in bold.
pub type Lines = BTreeMap<String, (usize, String)>;

/// One package of a wave.
#[derive(Debug, Default, Clone)]
pub struct Package {
    /// Number such as `W1-01`.
    pub id: String,
    /// Wave of the file.
    pub wave: u32,
    /// File of the wave.
    pub file: String,
    /// Line of the heading.
    pub line: usize,
    /// The lines under the heading.
    pub lines: Lines,
}

/// One step of a package.
#[derive(Debug, Default, Clone)]
pub struct Step {
    /// Number such as `W1-01.3`.
    pub id: String,
    /// Number of its package.
    pub package: String,
    /// Wave of the file.
    pub wave: u32,
    /// File of the wave.
    pub file: String,
    /// Line of the heading.
    pub line: usize,
    /// The lines under the heading.
    pub lines: Lines,
}

/// All packages and steps in the order of the files.
#[derive(Debug, Default)]
pub struct Plan {
    /// Packages of all waves.
    pub packages: Vec<Package>,
    /// Steps of all waves.
    pub steps: Vec<Step>,
}

/// The text of a line, empty if the entry has none.
#[must_use]
pub fn line<'a>(lines: &'a Lines, name: &str) -> &'a str {
    lines.get(name).map_or("", |(_, text)| text.as_str())
}
