// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the text of a query may contain. The server checks names, types and rights; this looks
//! for what the server would accept but the rules forbid.

use std::iter::Peekable;
use std::str::Chars;

use crate::Kind;

/// Words in lower case and single signs, without comments and without the content of quotes.
pub(crate) fn words(sql: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = sql.chars().peekable();
    while let Some(sign) = rest.next() {
        match sign {
            '-' if rest.peek() == Some(&'-') => skip_line(&mut rest),
            '/' if rest.peek() == Some(&'*') => skip_comment(&mut rest),
            '\'' | '"' => {
                skip_quote(&mut rest, sign);
                found.push(sign.to_string());
            }
            '$' => found.push(dollar(&mut rest)),
            _ if is_word(sign) => {
                let mut word = sign.to_ascii_lowercase().to_string();
                while let Some(next) = rest.next_if(|next| is_word(*next)) {
                    word.push(next.to_ascii_lowercase());
                }
                found.push(word);
            }
            _ if sign.is_whitespace() => {}
            _ => found.push(sign.to_string()),
        }
    }
    found
}

fn is_word(sign: char) -> bool {
    sign.is_alphanumeric() || sign == '_'
}

fn skip_line(rest: &mut Peekable<Chars<'_>>) {
    for sign in rest.by_ref() {
        if sign == '\n' {
            break;
        }
    }
}

fn skip_comment(rest: &mut Peekable<Chars<'_>>) {
    let mut last = ' ';
    rest.next();
    for sign in rest.by_ref() {
        if last == '*' && sign == '/' {
            break;
        }
        last = sign;
    }
}

fn skip_quote(rest: &mut Peekable<Chars<'_>>, quote: char) {
    while let Some(sign) = rest.next() {
        if sign == quote && rest.next_if_eq(&quote).is_none() {
            break;
        }
    }
}

/// A parameter such as `$1`, or a text between dollar signs, which is skipped.
fn dollar(rest: &mut Peekable<Chars<'_>>) -> String {
    let mut tag = String::from("$");
    while let Some(next) = rest.next_if(|next| is_word(*next)) {
        tag.push(next);
    }
    if rest.next_if_eq(&'$').is_some() {
        tag.push('$');
        let mut body = String::new();
        for sign in rest.by_ref() {
            body.push(sign);
            if body.ends_with(&tag) {
                break;
            }
        }
    }
    tag
}

fn has(words: &[String], wanted: &[&str]) -> bool {
    words
        .windows(wanted.len())
        .any(|part| part.iter().zip(wanted).all(|(word, want)| word == want))
}

fn has_any(words: &[String], wanted: &[&str]) -> bool {
    wanted.iter().any(|want| has(words, &[want]))
}

/// The rules that this query breaks. A `;` counts, because a file holds one statement.
pub(crate) fn query_findings(kind: Kind, sql: &str) -> Vec<&'static str> {
    let words = words(sql);
    let first = words.first().map_or("", String::as_str);
    let changes = has_any(&words, &["insert", "update", "delete", "merge", "truncate"]);
    let locks = ["update", "share", "no", "key"]
        .iter()
        .any(|next| has(&words, &["for", next]));
    let mut found = Vec::new();
    let mut rule = |broken: bool, text: &'static str| {
        if broken {
            found.push(text);
        }
    };
    let all_columns = [["select", "*"], [".", "*"], ["returning", "*"], [",", "*"]];
    rule(
        all_columns.iter().any(|pair| has(&words, pair)),
        "does not name its columns",
    );
    rule(
        has(&words, &[";"]),
        "is more than one statement, or ends with a semicolon",
    );
    rule(sql.contains('\\'), "contains a backslash");
    rule(
        has_any(&words, &["set_config", "query_to_xml", "ts_stat"]),
        "calls a forbidden function",
    );
    match kind {
        Kind::Read => {
            rule(
                !["select", "with"].contains(&first),
                "is not a reading statement",
            );
            rule(
                changes && !locks,
                "changes data although it is declared as reading",
            );
            rule(locks, "locks rows although it is declared as reading");
            rule(!has(&words, &["limit"]), "has no limit");
        }
        Kind::Write => {
            rule(
                !["insert", "update", "delete", "merge", "with"].contains(&first),
                "is not a changing statement",
            );
            rule(locks, "locks rows although it is not declared as locking");
        }
        Kind::Take => {
            rule(
                !["update", "delete", "with"].contains(&first) || !changes,
                "is not a changing statement",
            );
            rule(
                !has(&words, &["for", "update", "skip", "locked"]),
                "could wait for rows of others",
            );
            rule(!has(&words, &["limit"]), "has no limit");
        }
        Kind::Lock(_) => {
            rule(first != "select", "is not a locking statement");
            rule(!locks, "locks nothing");
            rule(
                !has(&words, &["order", "by"]),
                "does not lock in the order of the keys",
            );
            rule(
                has_any(&words, &["desc", "skip"]),
                "does not lock in the order of the keys",
            );
        }
    }
    found
}

/// Whether a migration would end the transaction in which it runs.
pub(crate) fn ends_transaction(sql: &str) -> bool {
    has_any(&words(sql), &["commit", "rollback", "abort", "savepoint"])
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: SCR-054.
    #[test]
    fn comments_and_quotes_are_not_read_as_words() {
        let sql =
            "SELECT a -- update\n/* delete */ , 'it''s; *' , \"drop\" , $1, $x$ ; $x$ FROM s.t";
        assert_eq!(
            words(sql),
            [
                "select", "a", ",", "'", ",", "\"", ",", "$1", ",", "$x$", "from", "s", ".", "t"
            ]
        );
    }

    // Verifies: SCR-054.
    #[test]
    fn refuses_what_the_server_would_accept_but_the_rules_forbid() {
        let refused = [
            (
                Kind::Read,
                "SELECT * FROM a.items LIMIT 1",
                "does not name its columns",
            ),
            (
                Kind::Read,
                "SELECT i.* FROM a.items i LIMIT 1",
                "does not name its columns",
            ),
            (
                Kind::Write,
                "INSERT INTO a.items VALUES ($1) RETURNING *",
                "does not name its columns",
            ),
            (Kind::Read, "SELECT id FROM a.items", "has no limit"),
            (
                Kind::Read,
                "SELECT id FROM a.items LIMIT 1;",
                "is more than one statement, or ends with a semicolon",
            ),
            (
                Kind::Read,
                "SELECT set_config('role', $1, true) LIMIT 1",
                "calls a forbidden function",
            ),
            (Kind::Read, "SELECT e'\\'' LIMIT 1", "contains a backslash"),
            (
                Kind::Read,
                "DELETE FROM a.items",
                "is not a reading statement",
            ),
            (
                Kind::Read,
                "WITH x AS (DELETE FROM a.items RETURNING id) SELECT id FROM x LIMIT 1",
                "changes data although it is declared as reading",
            ),
            (
                Kind::Read,
                "SELECT id FROM a.items LIMIT 1 FOR UPDATE",
                "locks rows although it is declared as reading",
            ),
            (
                Kind::Write,
                "SET ROLE b_write",
                "is not a changing statement",
            ),
            (
                Kind::Write,
                "WITH x AS (SELECT id FROM a.items FOR UPDATE) UPDATE a.items SET n = 1",
                "locks rows although it is not declared as locking",
            ),
            (
                Kind::Lock(1),
                "SELECT id FROM a.items WHERE id = ANY($1) FOR UPDATE",
                "does not lock in the order of the keys",
            ),
            (
                Kind::Lock(1),
                "SELECT id FROM a.items ORDER BY id DESC FOR UPDATE",
                "does not lock in the order of the keys",
            ),
            (
                Kind::Lock(1),
                "SELECT id FROM a.items ORDER BY id FOR UPDATE SKIP LOCKED",
                "does not lock in the order of the keys",
            ),
            (
                Kind::Lock(1),
                "SELECT id FROM a.items ORDER BY id",
                "locks nothing",
            ),
            (
                Kind::Take,
                "DELETE FROM a.items WHERE id IN (SELECT id FROM a.items LIMIT 9 FOR UPDATE)",
                "could wait for rows of others",
            ),
            (
                Kind::Take,
                "SELECT id FROM a.items LIMIT 9 FOR UPDATE SKIP LOCKED",
                "is not a changing statement",
            ),
            (
                Kind::Take,
                "DELETE FROM a.items WHERE id IN (SELECT id FROM a.items FOR UPDATE SKIP LOCKED)",
                "has no limit",
            ),
        ];
        for (kind, sql, finding) in refused {
            assert!(query_findings(kind, sql).contains(&finding), "{sql}");
        }
    }

    // Verifies: SCR-054.
    #[test]
    fn accepts_plain_queries_of_each_kind() {
        let accepted = [
            (
                Kind::Read,
                "SELECT count(*) FROM a.items WHERE id = $1 LIMIT 1",
            ),
            (
                Kind::Write,
                "INSERT INTO a.items (id) VALUES ($1) ON CONFLICT DO NOTHING RETURNING id",
            ),
            (
                Kind::Lock(1),
                "SELECT id FROM a.items WHERE id = ANY($1) ORDER BY id FOR NO KEY UPDATE",
            ),
            (
                Kind::Take,
                "UPDATE a.items SET n = 1 WHERE id IN (
                    SELECT id FROM a.items LIMIT 9 FOR UPDATE SKIP LOCKED) RETURNING id",
            ),
        ];
        for (kind, sql) in accepted {
            assert_eq!(query_findings(kind, sql), Vec::<&str>::new(), "{sql}");
        }
    }

    // Verifies: ARC-020.
    #[test]
    fn finds_a_migration_that_would_end_its_transaction() {
        assert!(ends_transaction("CREATE TABLE a.b (id uuid); COMMIT;"));
        assert!(!ends_transaction(
            "SELECT 'commit'; -- commit\nDO $$ BEGIN NULL; END; $$;"
        ));
    }
}
