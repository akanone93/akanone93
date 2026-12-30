// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Strict JSON: what two readers could take in two ways is refused.

/// The deepest nesting that is read.
const DEEPEST: usize = 16;

/// One value.
pub(crate) enum Json {
    /// Members in their order; no name twice, also not in another case.
    Object(Vec<(String, Json)>),
    /// Items.
    Array(Vec<Json>),
    /// A text; `escaped` if it was written with a backslash.
    Text { value: String, escaped: bool },
    /// A number as it was written.
    Number(String),
    /// `true`, `false` or `null`.
    Word,
}

/// Reads exactly one value with nothing but space around it.
pub(crate) fn read(bytes: &[u8]) -> Option<Json> {
    let mut reader = Reader {
        rest: core::str::from_utf8(bytes).ok()?,
    };
    let value = reader.value(0)?;
    reader.space();
    reader.rest.is_empty().then_some(value)
}

struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    fn space(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t', '\r', '\n']);
    }

    fn take(&mut self, mark: &str) -> bool {
        self.space();
        let found = self.rest.strip_prefix(mark);
        self.rest = found.unwrap_or(self.rest);
        found.is_some()
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > DEEPEST {
            return None;
        }
        if self.take("{") {
            return self.object(depth.checked_add(1)?);
        }
        if self.take("[") {
            return self.array(depth.checked_add(1)?);
        }
        if self.take("\"") {
            let (value, escaped) = self.text()?;
            return Some(Json::Text { value, escaped });
        }
        for word in ["true", "false", "null"] {
            if self.take(word) {
                return Some(Json::Word);
            }
        }
        self.number()
    }

    fn object(&mut self, depth: usize) -> Option<Json> {
        let mut members: Vec<(String, Json)> = Vec::new();
        if self.take("}") {
            return Some(Json::Object(members));
        }
        loop {
            let (name, escaped) = self.take("\"").then(|| self.text())??;
            let twice = members.iter().any(|one| one.0.eq_ignore_ascii_case(&name));
            if escaped || twice || !self.take(":") {
                return None;
            }
            members.push((name, self.value(depth)?));
            if self.take("}") {
                return Some(Json::Object(members));
            }
            if !self.take(",") {
                return None;
            }
        }
    }

    fn array(&mut self, depth: usize) -> Option<Json> {
        let mut items = Vec::new();
        if self.take("]") {
            return Some(Json::Array(items));
        }
        loop {
            items.push(self.value(depth)?);
            if self.take("]") {
                return Some(Json::Array(items));
            }
            if !self.take(",") {
                return None;
            }
        }
    }

    /// After the opening mark. A code point written as `\u` could hide any character: refused.
    fn text(&mut self) -> Option<(String, bool)> {
        let (mut value, mut escaped) = (String::new(), false);
        let mut chars = self.rest.chars();
        loop {
            match chars.next()? {
                '"' => break,
                '\\' => {
                    escaped = true;
                    value.push(match chars.next()? {
                        '"' => '"',
                        '\\' => '\\',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        _ => return None,
                    });
                }
                one if one.is_control() => return None,
                one => value.push(one),
            }
        }
        self.rest = chars.as_str();
        Some((value, escaped))
    }

    fn number(&mut self) -> Option<Json> {
        self.space();
        let end = self
            .rest
            .find(|one: char| !(one.is_ascii_digit() || "+-.eE".contains(one)))
            .unwrap_or(self.rest.len());
        let (number, rest) = self.rest.split_at_checked(end)?;
        let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        let plain = number.strip_prefix('-').unwrap_or(number);
        let (body, power) = match plain.split_once(['e', 'E']) {
            Some((body, power)) => (body, Some(power)),
            None => (plain, None),
        };
        let (whole, part) = match body.split_once('.') {
            Some((whole, part)) => (whole, Some(part)),
            None => (body, None),
        };
        let fits = digits(whole)
            && (whole == "0" || !whole.starts_with('0'))
            && part.is_none_or(digits)
            && power.is_none_or(|p| digits(p.strip_prefix(['+', '-']).unwrap_or(p)));
        self.rest = rest;
        fits.then(|| Json::Number(number.to_owned()))
    }
}
