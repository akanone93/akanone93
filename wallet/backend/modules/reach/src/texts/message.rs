// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! ICU `MessageFormat`: the places of a message and whether it is well formed (`RCH-003`). A
//! plural, ordinal or gender choice has a case `other`.

use std::collections::BTreeSet;

use crate::ReachError;

/// What a place takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A value as it is.
    Plain,
    /// A number, date or time that the runtime formats.
    Formatted,
    /// A plural choice.
    Plural,
    /// An ordinal choice.
    Ordinal,
    /// A choice by a word, such as a gender.
    Select,
}

/// Choices inside choices, at most.
const DEPTH: u8 = 4;

struct Reader<'a> {
    rest: core::str::Chars<'a>,
    found: BTreeSet<(String, Kind)>,
}

const BAD: ReachError = ReachError::TextIncomplete;

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.rest.clone().next()
    }

    fn space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.rest.next();
        }
    }

    /// A name, type or case key.
    fn word(&mut self) -> String {
        self.space();
        let mut word = String::new();
        while let Some(c) = self.peek() {
            if !(c.is_ascii_alphanumeric() || matches!(c, '_' | '=' | ':')) {
                break;
            }
            word.push(c);
            self.rest.next();
        }
        self.space();
        word
    }

    /// A quoted stretch: `'{'` to the next `'` stands for itself.
    fn quoted(&mut self) -> Result<(), ReachError> {
        match self.peek() {
            Some('\'') => {
                self.rest.next();
                Ok(())
            }
            Some('{' | '}' | '#') => {
                let closed = self.rest.by_ref().any(|c| c == '\'');
                closed.then_some(()).ok_or(BAD)
            }
            _ => Ok(()),
        }
    }

    /// Reads up to the `}` that ends this level, or to the end at level 0.
    fn message(&mut self, depth: u8) -> Result<(), ReachError> {
        loop {
            match self.rest.next() {
                None => return (depth == 0).then_some(()).ok_or(BAD),
                Some('}') => return (depth > 0).then_some(()).ok_or(BAD),
                Some('{') => self.argument(depth)?,
                Some('\'') => self.quoted()?,
                Some(_) => {}
            }
        }
    }

    fn argument(&mut self, depth: u8) -> Result<(), ReachError> {
        let name = self.word();
        if name.is_empty() {
            return Err(BAD);
        }
        let kind = match self.rest.next() {
            Some('}') => Kind::Plain,
            Some(',') => match self.word().as_str() {
                "plural" => Kind::Plural,
                "selectordinal" => Kind::Ordinal,
                "select" => Kind::Select,
                "number" | "date" | "time" => Kind::Formatted,
                _ => return Err(BAD),
            },
            _ => return Err(BAD),
        };
        self.found.insert((name, kind));
        match kind {
            Kind::Plain => Ok(()),
            Kind::Formatted => {
                // The style, if any, has no braces.
                let style = self.rest.by_ref().find(|c| matches!(c, '{' | '}'));
                (style == Some('}')).then_some(()).ok_or(BAD)
            }
            _ => self.cases(depth),
        }
    }

    fn cases(&mut self, depth: u8) -> Result<(), ReachError> {
        if depth >= DEPTH || self.rest.next() != Some(',') {
            return Err(BAD);
        }
        let mut other = false;
        loop {
            let case = self.word();
            if case.starts_with("offset:") {
                continue;
            }
            match self.rest.next() {
                Some('}') if case.is_empty() => return other.then_some(()).ok_or(BAD),
                Some('{') if !case.is_empty() => {
                    other |= case == "other";
                    self.message(depth.saturating_add(1))?;
                }
                _ => return Err(BAD),
            }
        }
    }
}

/// The places of a message.
///
/// # Errors
/// `TextIncomplete` for a message that is not well formed.
pub fn places(message: &str) -> Result<BTreeSet<(String, Kind)>, ReachError> {
    let mut reader = Reader {
        rest: message.chars(),
        found: BTreeSet::new(),
    };
    reader.message(0)?;
    Ok(reader.found)
}
