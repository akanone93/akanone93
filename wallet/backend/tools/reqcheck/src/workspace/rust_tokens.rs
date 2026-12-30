// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rust source as words, texts and signs, so that a check never takes a comment or a text for
//! code and never overlooks code that is written over several lines.

use std::iter::Peekable;
use std::str::Chars;

/// One piece of code. Comments, lifetimes, single characters and spaces are left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    /// A name, keyword or number.
    Word(String),
    /// The content of a string, with its escapes as written.
    Text(String),
    /// Any other sign.
    Sign(char),
}

/// The tokens of one file, each with the number of its line.
#[must_use]
pub fn tokens(source: &str) -> Vec<(usize, Token)> {
    let mut reader = Reader {
        rest: source.chars().peekable(),
        line: 1,
    };
    let mut found = Vec::new();
    while let Some(c) = reader.next() {
        let line = reader.line;
        let token = match c {
            '/' if reader.rest.peek() == Some(&'/') => {
                while reader.rest.next_if(|c| *c != '\n').is_some() {}
                None
            }
            '/' if reader.rest.peek() == Some(&'*') => {
                reader.block_comment();
                None
            }
            '"' => Some(Token::Text(reader.string())),
            '\'' => {
                reader.character();
                None
            }
            c if c.is_alphanumeric() || c == '_' => Some(reader.word(c)),
            c if c.is_whitespace() => None,
            c => Some(Token::Sign(c)),
        };
        found.extend(token.map(|token| (line, token)));
    }
    found
}

struct Reader<'a> {
    rest: Peekable<Chars<'a>>,
    line: usize,
}

impl Reader<'_> {
    fn next(&mut self) -> Option<char> {
        let c = self.rest.next()?;
        if c == '\n' {
            self.line = self.line.saturating_add(1);
        }
        Some(c)
    }

    /// The rest of a comment; comments of this form can hold others.
    fn block_comment(&mut self) {
        self.next();
        let mut depth = 1_usize;
        while depth > 0 {
            match (self.next(), self.rest.peek()) {
                (Some('*'), Some('/')) => {
                    self.next();
                    depth = depth.saturating_sub(1);
                }
                (Some('/'), Some('*')) => {
                    self.next();
                    depth = depth.saturating_add(1);
                }
                (None, _) => return,
                _ => {}
            }
        }
    }

    fn string(&mut self) -> String {
        let mut text = String::new();
        while let Some(c) = self.next().filter(|c| *c != '"') {
            text.push(c);
            if c == '\\' {
                text.extend(self.next());
            }
        }
        text
    }

    /// The rest of a single character, or nothing for a lifetime.
    fn character(&mut self) {
        let mut ahead = self.rest.clone();
        let escaped = ahead.next() == Some('\\');
        if escaped {
            self.next();
            self.next();
            while self.next().is_some_and(|c| c != '\'') {}
        } else if ahead.next() == Some('\'') {
            self.next();
            self.next();
        }
    }

    /// A word, or the string that it introduces (`r"…"`, `br#"…"#`).
    fn word(&mut self, first: char) -> Token {
        let mut word = String::from(first);
        while let Some(c) = self.rest.next_if(|c| c.is_alphanumeric() || *c == '_') {
            word.push(c);
        }
        if matches!(word.as_str(), "r" | "br" | "cr") {
            let mut ahead = self.rest.clone();
            let mut fence = String::from('"');
            while ahead.next_if_eq(&'#').is_some() {
                fence.push('#');
            }
            if ahead.next() == Some('"') {
                return Token::Text(self.raw_string(&fence));
            }
        }
        Token::Word(word)
    }

    fn raw_string(&mut self, fence: &str) -> String {
        while self.next().is_some_and(|c| c != '"') {}
        let mut text = String::new();
        while let Some(c) = self.next() {
            text.push(c);
            if let Some(content) = text.strip_suffix(fence) {
                return content.to_owned();
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: QLT-051.
    #[test]
    fn comments_texts_and_characters_are_not_code() {
        let source = "/* a /* b */ c */ d // e\n'\"' '\\'' 'x: \"f \\\" g\" r#\"h \" i\"# r#type";
        let word = |text: &str| Token::Word(text.to_owned());
        let text = |text: &str| Token::Text(text.to_owned());
        assert_eq!(
            tokens(source),
            [
                (1, word("d")),
                (2, word("x")),
                (2, Token::Sign(':')),
                (2, text("f \\\" g")),
                (2, text("h \" i")),
                (2, word("r")),
                (2, Token::Sign('#')),
                (2, word("type")),
            ]
        );
    }
}
