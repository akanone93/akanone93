// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A file of foreign origin stays in quarantine until its size, its type as found in the content
//! and its number of pages are allowed and the scanning service has found it clean (`SCR-060`).

/// The type found in the content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A picture of the type PNG.
    Png,
    /// A picture of the type JPEG.
    Jpeg,
    /// A document of the type PDF.
    Pdf,
    /// A spreadsheet of the type XLSX.
    Xlsx,
    /// A message of the type XML.
    Xml,
    /// A table of values with commas.
    Csv,
}

const KINDS: [(&str, Kind); 6] = [
    ("png", Kind::Png),
    ("jpeg", Kind::Jpeg),
    ("pdf", Kind::Pdf),
    ("xlsx", Kind::Xlsx),
    ("xml", Kind::Xml),
    ("csv", Kind::Csv),
];

impl Kind {
    /// The word of the type.
    #[must_use]
    pub fn word(self) -> &'static str {
        let found = KINDS.iter().find(|(_, kind)| *kind == self);
        found.map_or("", |(word, _)| word)
    }

    /// The type of this word.
    #[must_use]
    pub fn named(word: &str) -> Option<Self> {
        let found = KINDS.iter().find(|(name, _)| *name == word);
        found.map(|(_, kind)| *kind)
    }
}

/// What the reader of a file says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The content is of this type and has this many pages, sheets or records.
    Read {
        /// The type found in the content.
        kind: Kind,
        /// The number of pages, sheets or records.
        pages: u64,
    },
    /// The content is not of an allowed form.
    Refused,
}

impl Verdict {
    /// The line that the reader writes.
    #[must_use]
    pub fn line(self) -> String {
        match self {
            Self::Read { kind, pages } => format!("read {} {pages}", kind.word()),
            Self::Refused => "refused".to_owned(),
        }
    }

    /// The verdict of exactly such a line; nothing for anything else.
    #[must_use]
    pub fn of(line: &[u8]) -> Option<Self> {
        let line = std::str::from_utf8(line).ok()?;
        if line == "refused" {
            return Some(Self::Refused);
        }
        let (word, pages) = line.strip_prefix("read ")?.split_once(' ')?;
        Some(Self::Read {
            kind: Kind::named(word)?,
            pages: pages.parse().ok()?,
        })
    }
}

/// Where a file stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Nobody may use it yet.
    Quarantined,
    /// All checks passed.
    Released,
    /// Refused by its content or by the scan, and deleted.
    Deleted,
}

/// The answer of the file scanning service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scan {
    /// Nothing found.
    Clean,
    /// Something found.
    Infected,
}

/// The quarantine area. A change that fails leaves the file where it is.
pub trait Area {
    /// The bytes of a file in quarantine.
    fn bytes(&self, file: &str) -> Option<Vec<u8>>;
    /// Makes the file usable; false if that could not be done.
    fn release(&self, file: &str) -> bool;
    /// Removes the file; false if that could not be done.
    fn delete(&self, file: &str) -> bool;
}

/// The file scanning service; nothing if it does not answer.
pub trait Scanner {
    /// Scans these bytes.
    fn scan(&self, bytes: &[u8]) -> Option<Scan>;
}

/// What is allowed for one use.
#[derive(Clone, Copy, Debug)]
pub struct Allowed {
    /// The most bytes.
    pub size: usize,
    /// The types.
    pub kinds: &'static [Kind],
    /// The most pages.
    pub pages: u64,
}

/// Decides about one file. `read` asks the reader, which answers nothing if it did not end well;
/// such a file and one that the service did not scan stay in quarantine.
pub fn judge(
    area: &impl Area,
    scanner: &impl Scanner,
    read: impl FnOnce(&[u8]) -> Option<Verdict>,
    file: &str,
    allowed: Allowed,
) -> State {
    let deleted = || {
        if area.delete(file) {
            State::Deleted
        } else {
            State::Quarantined
        }
    };
    let Some(bytes) = area.bytes(file) else {
        return State::Quarantined;
    };
    if bytes.len() > allowed.size {
        return deleted();
    }
    match read(&bytes) {
        None => return State::Quarantined,
        Some(Verdict::Read { kind, pages })
            if allowed.kinds.contains(&kind) && pages <= allowed.pages => {}
        Some(_) => return deleted(),
    }
    match scanner.scan(&bytes) {
        Some(Scan::Clean) if area.release(file) => State::Released,
        Some(Scan::Infected) => deleted(),
        _ => State::Quarantined,
    }
}
