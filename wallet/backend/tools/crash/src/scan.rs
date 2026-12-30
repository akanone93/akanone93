// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The reader of one source file: it knows functions, comments and texts, and nothing more of
//! the language.

/// The forms of a call that writes or sends.
pub const FORMS: &[&str] = &[
    ".transaction(",
    ".transaction_boxed(",
    ".transaction_unless(",
    ".send(",
    "send_request(",
    "TcpStream::connect(",
    ".guard.register(",
    ".guard.end(",
    ".pins.check(",
    "provider.post(",
    "provider.reverse(",
    "chain_key()?.sign(",
    ".rewrap(",
    ".decline_online(",
];

const REGISTER: &str = ".step_boundary(";

/// A call that writes or sends without a boundary before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    /// The line, from 1.
    pub line: usize,
    /// The function in which it stands.
    pub function: String,
    /// The form of the call.
    pub form: &'static str,
}

/// What one file holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Scanned {
    /// The calls without a boundary.
    pub missing: Vec<Missing>,
    /// The lines of the calls of `step_boundary`.
    pub boundaries: Vec<usize>,
}

/// The source with comments and texts blanked, so that only code is left.
fn code(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(first) = rest.chars().next() {
        let skipped = comment(rest).or_else(|| text(rest));
        let taken = skipped.unwrap_or(first.len_utf8());
        let (part, after) = rest.split_at_checked(taken).unwrap_or((rest, ""));
        if skipped.is_some() {
            out.extend(part.chars().map(|c| if c == '\n' { c } else { ' ' }));
        } else {
            out.push_str(part);
        }
        rest = after;
    }
    out
}

/// The length of the comment at the start, if one starts there.
fn comment(rest: &str) -> Option<usize> {
    if rest.starts_with("//") {
        return Some(rest.find('\n').unwrap_or(rest.len()));
    }
    let mut inside = rest.strip_prefix("/*")?;
    let mut depth = 1_usize;
    while depth > 0 && !inside.is_empty() {
        if let Some(after) = inside.strip_prefix("*/") {
            (inside, depth) = (after, depth.saturating_sub(1));
        } else if let Some(after) = inside.strip_prefix("/*") {
            (inside, depth) = (after, depth.saturating_add(1));
        } else {
            let mut chars = inside.chars();
            chars.next();
            inside = chars.as_str();
        }
    }
    Some(rest.len().saturating_sub(inside.len()))
}

/// The length of the text or character at the start, if one starts there.
fn text(rest: &str) -> Option<usize> {
    let raw = rest.strip_prefix('r').map(|after| {
        let open = after.trim_start_matches('#');
        (after.len().saturating_sub(open.len()), open)
    });
    if let Some((hashes, open)) = raw
        && let Some(inside) = open.strip_prefix('"')
    {
        let close = format!("\"{}", "#".repeat(hashes));
        let end = inside
            .find(&close)
            .map_or(inside.len(), |at| at.saturating_add(close.len()));
        let head = rest.len().saturating_sub(inside.len());
        return Some(head.saturating_add(end));
    }
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let mut chars = rest.char_indices().skip(1);
    // A lifetime has no closing quote after one character.
    if quote == '\'' {
        let mut ahead = rest.chars().skip(1);
        if ahead.next() != Some('\\') && ahead.next() != Some('\'') {
            return None;
        }
    }
    while let Some((at, c)) = chars.next() {
        if c == '\\' {
            chars.next();
        } else if c == quote {
            return Some(at.saturating_add(1));
        }
    }
    Some(rest.len())
}

/// A function whose body is being read.
struct Function {
    name: String,
    depth: usize,
    registered: bool,
}

#[derive(Default)]
struct Reader {
    depth: usize,
    /// Round and square brackets, in which a `;` ends nothing.
    brackets: usize,
    open: Vec<Function>,
    pending: Option<String>,
    skip_next: bool,
    skipped_below: Option<usize>,
    /// A boundary outside every function, as in a macro.
    outside: bool,
    found: Scanned,
}

impl Reader {
    fn brace(&mut self, sign: char) {
        match sign {
            '{' => {
                if self.skip_next {
                    self.skip_next = false;
                    self.skipped_below = self.skipped_below.or(Some(self.depth));
                }
                if let Some(name) = self.pending.take() {
                    let depth = self.depth;
                    self.open.push(Function {
                        name,
                        depth,
                        registered: false,
                    });
                }
                self.depth = self.depth.saturating_add(1);
            }
            '}' => {
                self.depth = self.depth.saturating_sub(1);
                if self.skipped_below == Some(self.depth) {
                    self.skipped_below = None;
                }
                if self.open.last().is_some_and(|f| f.depth == self.depth) {
                    self.open.pop();
                }
            }
            '(' | '[' => self.brackets = self.brackets.saturating_add(1),
            ')' | ']' => self.brackets = self.brackets.saturating_sub(1),
            ';' if self.brackets == 0 => {
                self.pending = None;
                self.skip_next = false;
            }
            _ => {}
        }
    }

    fn call(&mut self, rest: &str, line: usize) {
        if self.skipped_below.is_some() {
            return;
        }
        if rest.starts_with(REGISTER) {
            self.found.boundaries.push(line);
            if let Some(function) = self.open.last_mut() {
                function.registered = true;
            } else {
                self.outside = true;
            }
            return;
        }
        let Some(form) = FORMS.iter().find(|form| rest.starts_with(**form)) else {
            return;
        };
        let function = self.open.last_mut();
        let registered = function.map(|function| {
            (
                core::mem::replace(&mut function.registered, false),
                function.name.clone(),
            )
        });
        // A call outside every function, as in a macro, is listed under `-`.
        let (registered, function) =
            registered.unwrap_or_else(|| (core::mem::take(&mut self.outside), "-".to_owned()));
        if !registered {
            self.found.missing.push(Missing {
                line,
                function,
                form,
            });
        }
    }
}

/// The name of the function that is declared at the start of `rest`.
fn declared(rest: &str) -> Option<String> {
    let after = rest.strip_prefix("fn ")?;
    let name: String = after
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

/// Reads one source file.
#[must_use]
pub fn scan(source: &str) -> Scanned {
    let code = code(source);
    let mut reader = Reader::default();
    let mut line = 1_usize;
    let mut before = ' ';
    for (at, sign) in code.char_indices() {
        let rest = code.get(at..).unwrap_or_default();
        if sign == '\n' {
            line = line.saturating_add(1);
        }
        if rest.starts_with("#[cfg(test)]") {
            reader.skip_next = true;
        }
        if !(before.is_alphanumeric() || before == '_')
            && let Some(name) = declared(rest)
        {
            reader.pending = Some(name);
        }
        reader.call(rest, line);
        reader.brace(sign);
        before = sign;
    }
    reader.found
}
