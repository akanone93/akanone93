// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `DLV-005`: a published interface only grows. The picture of `wallet/proto` is one line for
//! each field, value and method, with its number and type.

use std::collections::BTreeSet;

/// Words and signs of an interface file, without comments.
fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut chars = text.chars().peekable();
    let word = |c: char| c.is_alphanumeric() || "_.-".contains(c);
    while let Some(c) = chars.next() {
        if c == '/' && chars.peek() == Some(&'/') {
            chars.by_ref().find(|c| *c == '\n');
        } else if c == '/' && chars.peek() == Some(&'*') {
            let mut last = ' ';
            chars.by_ref().find(|c| {
                let end = last == '*' && *c == '/';
                last = *c;
                end
            });
        } else if c == '"' || c == '\'' {
            let mut escaped = false;
            let body: String = std::iter::from_fn(|| chars.next())
                .take_while(|n| {
                    let end = *n == c && !escaped;
                    escaped = *n == '\\' && !escaped;
                    !end
                })
                .collect();
            words.push(format!("\"{body}\""));
        } else if word(c) {
            let mut whole = String::from(c);
            while let Some(next) = chars.next_if(|c| word(*c)) {
                whole.push(next);
            }
            words.push(whole);
        } else if !c.is_whitespace() {
            words.push(c.to_string());
        }
    }
    words
}

/// The words of one statement, up to `;` or the block that it opens; none at a closing brace.
struct Statement {
    head: Vec<String>,
    opens: bool,
}

/// Cuts the words into statements. Braces inside an option value stay inside its statement.
fn statement(words: &mut std::vec::IntoIter<String>) -> Option<Statement> {
    let mut head = Vec::new();
    let mut depth = 0_u32;
    for word in words.by_ref() {
        let option = head.first().is_some_and(|w| w == "option" || w == "rpc") || depth > 0;
        match word.as_str() {
            ";" | "}" if depth == 0 => return Some(Statement { head, opens: false }),
            "{" if !option => return Some(Statement { head, opens: true }),
            "[" | "{" => depth = depth.saturating_add(1),
            "]" | "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
        let end = word == "}";
        head.push(word);
        // A method with a body of options ends at its brace.
        if end && depth == 0 && head.first().is_some_and(|w| w == "rpc") {
            return Some(Statement { head, opens: false });
        }
    }
    None
}

/// The line of a field, value or method.
fn line(scope: &[(String, String)], head: &[String]) -> Result<Option<String>, String> {
    let name: Vec<&str> = scope.iter().map(|(_, n)| n.as_str()).collect();
    let name = name.join(".");
    let first = head.first().map_or("", String::as_str);
    if ["", "syntax", "import", "package", "option", "reserved"].contains(&first) {
        return Ok(None);
    }
    let cut = head
        .iter()
        .position(|w| w == "[" || (first == "rpc" && w == "{"));
    let said = head.get(..cut.unwrap_or(head.len())).unwrap_or_default();
    if first == "rpc" {
        return Ok(Some(format!("{name} {}", said.join(" "))));
    }
    match said {
        [before @ .., field, equals, number] if equals == "=" => {
            let kind = before.join(" ");
            let one_of = scope.last().filter(|(k, _)| k == "oneof");
            let mark = one_of.map_or("", |_| " oneof");
            // No `=` or `:`, which secret scanners read as an assignment.
            Ok(Some(
                format!("{name}.{field} {number} {kind}{mark}")
                    .trim_end()
                    .to_owned(),
            ))
        }
        _ => Err(format!("cannot read `{}` in {name}", head.join(" "))),
    }
}

/// The picture of one interface file.
///
/// # Errors
/// Refuses a statement that it does not know, so that nothing is passed over.
pub fn picture(text: &str) -> Result<BTreeSet<String>, String> {
    let mut lines = BTreeSet::new();
    let mut words = words(text).into_iter();
    let mut scope: Vec<(String, String)> = Vec::new();
    let mut package = String::new();
    while let Some(Statement { head, opens }) = statement(&mut words) {
        let kind = head.first().cloned().unwrap_or_default();
        if kind == "package" {
            package = head.get(1).cloned().unwrap_or_default();
        }
        if opens {
            let name = head.get(1).cloned().unwrap_or_default();
            if !["message", "enum", "service", "oneof", "extend"].contains(&kind.as_str()) {
                return Err(format!("unknown block `{}`", head.join(" ")));
            }
            let name = match kind.as_str() {
                "oneof" => name,
                _ if scope.is_empty() => format!("{package}.{name}"),
                _ => name,
            };
            if kind != "oneof" {
                lines.insert(format!("{kind} {name}"));
            }
            scope.push((kind, name));
        } else if head.is_empty() {
            // Either `;` alone or the end of a block.
            scope.pop();
        } else {
            let mut named = scope.clone();
            named.retain(|(k, _)| k != "oneof");
            if scope.last().is_some_and(|(k, _)| k == "oneof") {
                named.push(("oneof".to_owned(), String::new()));
            }
            let said = line(&named, &head)?;
            lines.extend(said.map(|l| l.replace("..", ".")));
        }
    }
    Ok(lines)
}
