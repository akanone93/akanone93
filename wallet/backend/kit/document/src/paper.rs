// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What stands on a paper, in words that are ready. The renderer adds none of its own.

use serde::{Deserialize, Serialize};

/// The most bytes of a paper as text.
pub const MOST_INPUT: usize = 16 << 20;
/// The most characters of one text.
const MOST_TEXT: usize = 8_000;
/// The most characters of a cell, so that a row always fits on a page.
const MOST_CELL: usize = 400;
/// The most columns of a table.
const MOST_COLUMNS: usize = 8;
/// The most rows of all tables of a paper.
const MOST_ROWS: usize = 50_000;
/// The most parts of a paper.
const MOST_BLOCKS: usize = 500;
/// The most bytes of the address in a QR code.
const MOST_ADDRESS: usize = 600;

/// How the paper looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    /// A letter, receipt or statement.
    #[default]
    Sheet,
    /// A poster: large words and a large code in the middle.
    Poster,
}

/// A column of a table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    /// Its heading.
    pub title: String,
    /// It holds amounts or numbers: they stand at the end of the cell.
    pub number: bool,
    /// Its part of the width, compared with the other columns.
    pub share: u8,
}

/// A part of a paper.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Block {
    /// A heading below the title.
    Heading(String),
    /// A paragraph.
    Text(String),
    /// Names with their values.
    Pairs(Vec<[String; 2]>),
    /// A table; its heading stands again on every page.
    Table {
        /// The columns.
        columns: Vec<Column>,
        /// The rows, each with one text for every column.
        rows: Vec<Vec<String>>,
    },
    /// A QR code.
    Code {
        /// What it holds.
        address: String,
        /// The short code below it, for people who type it.
        short: String,
        /// What it is, for people who cannot see it.
        meaning: String,
    },
}

/// A paper.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paper {
    /// Tag of its language.
    pub language: String,
    /// It is read from right to left.
    pub right_to_left: bool,
    /// Its title.
    pub title: String,
    /// Who gives it out.
    pub issuer: String,
    /// When it was made, in UTC, such as `2026-12-01T09:15:04.120Z`.
    pub made_at: String,
    /// How it looks.
    pub look: Look,
    /// Colour of the headings, red, green and blue.
    pub colour: [u8; 3],
    /// Its parts from top to bottom.
    pub blocks: Vec<Block>,
}

/// A text of one line that prints: no control character.
fn prints(text: &str, most: usize) -> bool {
    text.chars().count() <= most && !text.chars().any(char::is_control)
}

fn table(columns: &[Column], rows: &[Vec<String>]) -> bool {
    (1..=MOST_COLUMNS).contains(&columns.len())
        && columns
            .iter()
            .all(|c| c.share > 0 && prints(&c.title, MOST_CELL))
        && rows
            .iter()
            .all(|row| row.len() == columns.len() && row.iter().all(|cell| prints(cell, MOST_CELL)))
}

impl Paper {
    /// Whether every part is within what the renderer takes. Nothing is cut or left out: a paper
    /// that does not fit is refused.
    #[must_use]
    pub fn sound(&self) -> bool {
        let rows = self.blocks.iter().map(|block| match block {
            Block::Table { rows, .. } => rows.len(),
            Block::Pairs(pairs) => pairs.len(),
            _ => 0,
        });
        let rows = rows.fold(0_usize, usize::saturating_add);
        let fits = |block: &Block| match block {
            Block::Heading(text) => !text.is_empty() && prints(text, MOST_CELL),
            Block::Text(text) => !text.is_empty() && prints(text, MOST_TEXT),
            Block::Pairs(pairs) => {
                !pairs.is_empty() && pairs.iter().flatten().all(|text| prints(text, MOST_CELL))
            }
            Block::Table { columns, rows } => table(columns, rows),
            Block::Code {
                address,
                short,
                meaning,
            } => {
                (1..=MOST_ADDRESS).contains(&address.len())
                    && prints(address, MOST_ADDRESS)
                    && prints(short, MOST_CELL)
                    && !meaning.is_empty()
                    && prints(meaning, MOST_CELL)
            }
        };
        let tag = |c: char| c.is_ascii_alphanumeric() || c == '-';
        (2..=35).contains(&self.language.len())
            && self.language.chars().all(tag)
            && !self.title.is_empty()
            && prints(&self.title, MOST_CELL)
            && !self.issuer.is_empty()
            && prints(&self.issuer, MOST_CELL)
            && prints(&self.made_at, 40)
            && self.blocks.len() <= MOST_BLOCKS
            && rows <= MOST_ROWS
            && self.blocks.iter().all(fits)
    }

    /// The paper as the renderer reads it; nothing if it is not sound or too long.
    #[must_use]
    pub fn written(&self) -> Option<Vec<u8>> {
        let bytes = self.sound().then(|| serde_json::to_vec(self).ok())??;
        (bytes.len() <= MOST_INPUT).then_some(bytes)
    }

    /// The paper that these bytes say; nothing if it is not sound.
    #[must_use]
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let paper: Self = serde_json::from_slice(bytes).ok()?;
        paper.sound().then_some(paper)
    }
}
