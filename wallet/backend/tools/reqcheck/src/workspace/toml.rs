// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A small strict reader of TOML. It knows the forms that manifests, lock files and tool settings
//! of the wallet system use and refuses every other one, so that nothing is passed over.

use std::collections::BTreeMap;
use std::iter::Peekable;
use std::str::Chars;

/// One TOML table.
pub type Table = BTreeMap<String, Value>;

/// One TOML value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// A string without escapes.
    Text(String),
    /// `true` or `false`.
    Flag(bool),
    /// A whole number, as written.
    Number(String),
    /// An array, or the tables of one `[[name]]`.
    List(Vec<Value>),
    /// A table, written with a header, dotted keys or in one line.
    Table(Table),
}

impl Value {
    /// The text of a string; none for every other value.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The table; none for every other value.
    #[must_use]
    pub fn table(&self) -> Option<&Table> {
        match self {
            Self::Table(table) => Some(table),
            _ => None,
        }
    }

    /// The members of an array; empty for every other value.
    #[must_use]
    pub fn list(&self) -> &[Self] {
        match self {
            Self::List(list) => list,
            _ => &[],
        }
    }
}

/// The table under the given keys; none if one of them is missing or no table.
#[must_use]
pub fn table_at<'a>(table: &'a Table, keys: &[&str]) -> Option<&'a Table> {
    keys.iter()
        .try_fold(table, |inner, key| inner.get(*key)?.table())
}

/// Reads one file.
///
/// # Errors
/// Refuses, with the number of the line, a form that this reader does not know: escapes and
/// strings over several lines, numbers that are not whole, dates, and a key that is set twice.
pub fn read(text: &str) -> Result<Table, String> {
    let mut reader = Reader {
        rest: text.chars().peekable(),
        line: 1,
    };
    let mut root = Table::new();
    match reader.document(&mut root) {
        Some(()) => Ok(root),
        None => Err(format!(
            "line {}: a form that the check does not understand",
            reader.line
        )),
    }
}

struct Reader<'a> {
    rest: Peekable<Chars<'a>>,
    line: usize,
}

impl Reader<'_> {
    fn document(&mut self, root: &mut Table) -> Option<()> {
        let mut current: Vec<String> = Vec::new();
        loop {
            self.blank();
            if self.rest.peek().is_none() {
                return Some(());
            }
            if self.take('[') {
                let many = self.take('[');
                current = self.keys()?;
                self.expect(']')?;
                if many {
                    self.expect(']')?;
                }
                open(root, &current, many)?;
            } else {
                self.pair(enter(root, &current)?)?;
            }
            self.end_of_line()?;
        }
    }

    /// `key = value`, where the key may be dotted.
    fn pair(&mut self, table: &mut Table) -> Option<()> {
        let mut keys = self.keys()?;
        let last = keys.pop()?;
        self.expect('=')?;
        self.space();
        let value = self.value()?;
        let table = enter(table, &keys)?;
        table.insert(last, value).is_none().then_some(())
    }

    fn keys(&mut self) -> Option<Vec<String>> {
        let mut keys = Vec::new();
        loop {
            self.space();
            keys.push(match self.rest.peek()? {
                '"' | '\'' => self.string()?,
                _ => self.word()?,
            });
            self.space();
            if !self.take('.') {
                return Some(keys);
            }
        }
    }

    fn word(&mut self) -> Option<String> {
        let mut word = String::new();
        while let Some(c) = self
            .rest
            .next_if(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        {
            word.push(c);
        }
        (!word.is_empty()).then_some(word)
    }

    fn value(&mut self) -> Option<Value> {
        match self.rest.peek()? {
            '"' | '\'' => self.string().map(Value::Text),
            '[' => self.array(),
            '{' => self.inline_table(),
            _ => match self.word()?.as_str() {
                "true" => Some(Value::Flag(true)),
                "false" => Some(Value::Flag(false)),
                number => {
                    let digits = number.strip_prefix('-').unwrap_or(number);
                    let whole = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit());
                    whole.then(|| Value::Number(number.to_owned()))
                }
            },
        }
    }

    fn string(&mut self) -> Option<String> {
        let quote = self.rest.next()?;
        let mut text = String::new();
        loop {
            match self.rest.next()? {
                c if c == quote => break,
                '\n' => return None,
                '\\' if quote == '"' => return None,
                c => text.push(c),
            }
        }
        // A third quotation mark would open a string over several lines.
        (!text.is_empty() || self.rest.peek() != Some(&quote)).then_some(text)
    }

    fn array(&mut self) -> Option<Value> {
        self.expect('[')?;
        let mut list = Vec::new();
        loop {
            self.blank();
            if self.take(']') {
                return Some(Value::List(list));
            }
            list.push(self.value()?);
            self.blank();
            if !self.take(',') {
                self.expect(']')?;
                return Some(Value::List(list));
            }
        }
    }

    fn inline_table(&mut self) -> Option<Value> {
        self.expect('{')?;
        let mut table = Table::new();
        self.space();
        if self.take('}') {
            return Some(Value::Table(table));
        }
        loop {
            self.pair(&mut table)?;
            self.space();
            if !self.take(',') {
                self.expect('}')?;
                return Some(Value::Table(table));
            }
        }
    }

    fn take(&mut self, wanted: char) -> bool {
        self.rest.next_if_eq(&wanted).is_some()
    }

    fn expect(&mut self, wanted: char) -> Option<()> {
        self.take(wanted).then_some(())
    }

    fn space(&mut self) {
        while self.rest.next_if(|c| matches!(c, ' ' | '\t')).is_some() {}
    }

    /// Spaces, line ends and comments.
    fn blank(&mut self) {
        loop {
            self.space();
            self.comment();
            if self.take('\n') {
                self.line = self.line.saturating_add(1);
            } else if !self.take('\r') {
                return;
            }
        }
    }

    fn comment(&mut self) {
        if self.take('#') {
            while self.rest.next_if(|c| *c != '\n').is_some() {}
        }
    }

    fn end_of_line(&mut self) -> Option<()> {
        self.space();
        self.comment();
        self.take('\r');
        matches!(self.rest.peek(), None | Some('\n')).then_some(())
    }
}

/// The table of a header: a new one at the end of the list for `[[name]]`.
fn open(root: &mut Table, keys: &[String], many: bool) -> Option<()> {
    if !many {
        return enter(root, keys).map(|_| ());
    }
    let (last, before) = keys.split_last()?;
    let value = enter(root, before)?
        .entry(last.clone())
        .or_insert_with(|| Value::List(Vec::new()));
    match value {
        Value::List(tables) => tables.push(Value::Table(Table::new())),
        _ => return None,
    }
    Some(())
}

/// The table under these keys, made where it is missing. The last table of a list counts.
fn enter<'a>(table: &'a mut Table, keys: &[String]) -> Option<&'a mut Table> {
    let mut table = table;
    for key in keys {
        let inner = table
            .entry(key.clone())
            .or_insert_with(|| Value::Table(Table::new()));
        table = match inner {
            Value::Table(table) => table,
            Value::List(list) => match list.last_mut()? {
                Value::Table(table) => table,
                _ => return None,
            },
            _ => return None,
        };
    }
    Some(table)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;

    // Verifies: ARC-090.
    #[test]
    fn reads_headers_comments_dotted_keys_and_lists() {
        let text = "a.b = \"x#y\" # c\r\n[package] # d\nname = 'n'\n\
            [target.'cfg(unix)'.dependencies]\nt = { version = \"1\", optional = true }\n\
            [[bin]]\nn = 1\n[[bin]]\nn = 2\n[l]\nm = [ # e\n  \"p\",\n  \"q\", # f\n]\n";
        let root = read(text).unwrap();
        assert_eq!(table_at(&root, &["a"]).unwrap()["b"].text(), Some("x#y"));
        let package = table_at(&root, &["package"]).unwrap();
        assert_eq!(package["name"].text(), Some("n"));
        let unix = table_at(&root, &["target", "cfg(unix)", "dependencies", "t"]).unwrap();
        assert_eq!(unix["optional"], Value::Flag(true));
        assert_eq!(root["bin"].list().len(), 2);
        assert_eq!(table_at(&root, &["l"]).unwrap()["m"].list().len(), 2);
    }

    // Verifies: ARC-090.
    #[test]
    fn refuses_every_form_it_does_not_know() {
        for text in [
            "a",
            "a = ",
            "a = 1.5",
            "a = 1979-05-27",
            "a = \"\\u0062\"",
            "a = \"\"\"b\"\"\"",
            "a = \"b",
            "a = [1, 2",
            "a = { b = 1",
            "[a",
            "[[a]",
            "[a] b = 1",
            "a = 1 b = 2",
            "a = 1\na = 2",
            "a = 1\n[a.b]",
            "a = {b = 1}\n[[a]]",
        ] {
            assert!(read(text).is_err(), "{text}");
        }
        assert!(read("x = 1\n\ny = ?").unwrap_err().starts_with("line 3:"));
    }
}
