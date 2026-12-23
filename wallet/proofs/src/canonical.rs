// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The canonical form: one JSON object, members sorted by their bytes, no white space, every
//! value a text or a list of texts, nothing empty, no member twice, characters escaped only where
//! JSON demands it and then as in RFC 8785.
//!
//! A content has one member more, `rows`, a list of such objects. In a statement this is refused.
//!
//! The reader knows only this small grammar, whose nesting has a fixed depth, and so no recursion.
//! It then writes what it has read and compares: any other order or escape differs and is refused.

use alloc::borrow::ToOwned as _;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::Refusal;

/// The value of a member. A nested object, a number or a mark does not exist.
#[derive(Clone, PartialEq, Eq)]
pub enum Value {
    /// One text, not empty.
    Text(String),
    /// A list of texts, not empty and without an empty text.
    List(Vec<String>),
}

/// The members of one canonical object. Two objects with the same members have the same bytes.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Object(BTreeMap<String, Value>);

impl Object {
    /// An object without members.
    #[must_use]
    pub const fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// Adds a member. Refuses an empty name, an empty value and a name that is already there.
    ///
    /// # Errors
    /// [`Refusal::Content`]; the object must then be thrown away.
    pub fn put(&mut self, name: &str, value: Value) -> Result<(), Refusal> {
        let empty = match &value {
            Value::Text(text) => text.is_empty(),
            Value::List(texts) => texts.is_empty() || texts.iter().any(String::is_empty),
        };
        if name.is_empty() || empty || self.0.insert(name.to_owned(), value).is_some() {
            return Err(Refusal::Content);
        }
        Ok(())
    }

    /// Takes a member out, so that what is left at the end is unknown.
    pub fn take(&mut self, name: &str) -> Option<Value> {
        self.0.remove(name)
    }

    /// Refuses members that nobody has taken.
    ///
    /// # Errors
    /// [`Refusal::Content`] if a member is left.
    pub fn finish(self) -> Result<(), Refusal> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Refusal::Content)
        }
    }

    /// The canonical text.
    #[must_use]
    pub fn write(&self) -> String {
        let mut out = String::from("{");
        self.write_members(&mut out, |_| true);
        out.push('}');
        out
    }

    /// Writes the members whose names are asked for. Before each one, a comma stands if anything
    /// is there already.
    fn write_members(&self, out: &mut String, wanted: impl Fn(&str) -> bool) {
        for (name, value) in self.0.iter().filter(|(name, _)| wanted(name)) {
            write_name(out, name);
            match value {
                Value::Text(text) => write_text(out, text),
                Value::List(texts) => {
                    out.push('[');
                    for (place, text) in texts.iter().enumerate() {
                        separate(out, place);
                        write_text(out, text);
                    }
                    out.push(']');
                }
            }
        }
    }

    /// Reads canonical bytes of at most `limit` bytes. Every accepted input is exactly what
    /// [`Object::write`] gives for the result; everything else is refused.
    ///
    /// # Errors
    /// [`Refusal::Size`] above the limit, otherwise [`Refusal::Form`].
    pub fn read(bytes: &[u8], limit: usize) -> Result<Self, Refusal> {
        if bytes.len() > limit {
            return Err(Refusal::Size);
        }
        let rest = core::str::from_utf8(bytes).map_err(|_| Refusal::Form)?;
        let object = Reader { rest }.whole(Reader::object).ok_or(Refusal::Form)?;
        if object.write().as_bytes() == bytes {
            Ok(object)
        } else {
            Err(Refusal::Form)
        }
    }
}

const ROWS: &str = "rows";

/// The form of a content: an object that has the member `rows` beside its others, a list of
/// objects, which may be empty.
pub(crate) struct Sheet {
    /// The members beside `rows`.
    pub(crate) rest: Object,
    /// The rows.
    pub(crate) rows: Vec<Object>,
}

impl Sheet {
    /// The canonical text.
    pub(crate) fn write(&self) -> String {
        let mut out = String::from("{");
        self.rest.write_members(&mut out, |name| name < ROWS);
        write_name(&mut out, ROWS);
        out.push('[');
        for (place, row) in self.rows.iter().enumerate() {
            separate(&mut out, place);
            out.push_str(&row.write());
        }
        out.push(']');
        self.rest.write_members(&mut out, |name| name > ROWS);
        out.push('}');
        out
    }

    /// As [`Object::read`], for this form.
    pub(crate) fn read(bytes: &[u8], limit: usize) -> Result<Self, Refusal> {
        if bytes.len() > limit {
            return Err(Refusal::Size);
        }
        let rest = core::str::from_utf8(bytes).map_err(|_| Refusal::Form)?;
        let sheet = Reader { rest }.whole(Reader::sheet).ok_or(Refusal::Form)?;
        if sheet.write().as_bytes() == bytes {
            Ok(sheet)
        } else {
            Err(Refusal::Form)
        }
    }
}

fn separate(out: &mut String, place: usize) {
    if place > 0 {
        out.push(',');
    }
}

fn write_name(out: &mut String, name: &str) {
    separate(out, usize::from(!out.ends_with('{')));
    write_text(out, name);
    out.push(':');
}

fn write_text(out: &mut String, text: &str) {
    out.push('"');
    for letter in text.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\0'..='\u{1f}' => {
                let code = u32::from(letter);
                out.push_str("\\u00");
                out.extend(
                    [code >> 4, code & 15]
                        .iter()
                        .filter_map(|half| char::from_digit(*half, 16)),
                );
            }
            _ => out.push(letter),
        }
    }
    out.push('"');
}

/// Reads from the front. Every step takes at least one character, so every loop ends with the
/// input. `None` means: not this grammar.
struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    /// Reads one thing and refuses text after it.
    fn whole<T>(mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        let thing = read(&mut self)?;
        self.rest.is_empty().then_some(thing)
    }

    fn sheet(&mut self) -> Option<Sheet> {
        let (mut rest, mut rows) = (Object::new(), None);
        self.need('{')?;
        loop {
            let name = self.text()?;
            self.need(':')?;
            if name == ROWS {
                if rows.replace(self.rows()?).is_some() {
                    return None;
                }
            } else {
                rest.put(&name, self.value()?).ok()?;
            }
            if !self.found(',') {
                break;
            }
        }
        self.need('}')?;
        rows.map(|rows| Sheet { rest, rows })
    }

    fn rows(&mut self) -> Option<Vec<Object>> {
        let mut rows = Vec::new();
        self.need('[')?;
        if self.found(']') {
            return Some(rows);
        }
        loop {
            rows.push(self.object()?);
            if !self.found(',') {
                break;
            }
        }
        self.need(']')?;
        Some(rows)
    }

    fn object(&mut self) -> Option<Object> {
        let mut object = Object::new();
        self.need('{')?;
        if !self.found('}') {
            loop {
                let name = self.text()?;
                self.need(':')?;
                let value = self.value()?;
                object.put(&name, value).ok()?;
                if !self.found(',') {
                    break;
                }
            }
            self.need('}')?;
        }
        Some(object)
    }

    fn value(&mut self) -> Option<Value> {
        if !self.found('[') {
            return self.text().map(Value::Text);
        }
        let mut texts = Vec::new();
        loop {
            texts.push(self.text()?);
            if !self.found(',') {
                break;
            }
        }
        self.need(']')?;
        Some(Value::List(texts))
    }

    fn text(&mut self) -> Option<String> {
        self.need('"')?;
        let mut text = String::new();
        loop {
            match self.next()? {
                '"' => return Some(text),
                '\\' => text.push(self.escape()?),
                '\0'..='\u{1f}' => return None,
                letter => text.push(letter),
            }
        }
    }

    fn escape(&mut self) -> Option<char> {
        match self.next()? {
            same @ ('"' | '\\') => Some(same),
            'b' => Some('\u{8}'),
            't' => Some('\t'),
            'n' => Some('\n'),
            'f' => Some('\u{c}'),
            'r' => Some('\r'),
            'u' => {
                let (digits, rest) = self.rest.split_at_checked(4)?;
                self.rest = rest;
                char::from_u32(u32::from_str_radix(digits, 16).ok()?)
            }
            _ => None,
        }
    }

    fn next(&mut self) -> Option<char> {
        let mut letters = self.rest.chars();
        let letter = letters.next()?;
        self.rest = letters.as_str();
        Some(letter)
    }

    fn found(&mut self, mark: char) -> bool {
        let rest = self.rest.strip_prefix(mark);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn need(&mut self, mark: char) -> Option<()> {
        self.found(mark).then_some(())
    }
}
