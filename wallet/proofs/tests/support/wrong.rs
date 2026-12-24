// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Contents that no reader accepts, each one change away from a right one.

use proofs::{Channel, Refusal, content};

use super::confirm::{QUOTE, binding, payment};

const FORM: &[(&str, &str, &str)] = &[
    ("white space", ":", ": "),
    (
        "members of a row in another order",
        r#""key":"amount","type":"amount""#,
        r#""type":"amount","key":"amount""#,
    ),
    (
        "an empty value",
        r#""value":"Abebe Bikila""#,
        r#""value":"""#,
    ),
    ("a list among the rows", r#""rows":["#, r#""rows":[[],"#),
    ("rows twice", r#""rows":["#, r#""rows":[],"rows":["#),
    (
        "rows that are a text",
        r#""rows":["#,
        r#""rows":"none","rowz":["#,
    ),
    ("a version that is a number", r#""v":"1""#, r#""v":1"#),
];

const CONTENT: &[(&str, &str, &str)] = &[
    ("an amount with groups", "500.00 ETB", "1,250.00 ETB"),
    ("an amount with too few decimals", "500.00 ETB", "500.0 ETB"),
    ("an unknown currency", "500.00 ETB", "500.00 QQQ"),
    ("an unknown act", "payment_send", "payment_gift"),
    ("an act with other rows", "payment_send", "mandate"),
    ("an act without rows", "payment_send", "sign_in"),
    (
        "a type that is not that of the value",
        r#""type":"phone""#,
        r#""type":"account""#,
    ),
    (
        "a type that the row does not have",
        r#""type":"name""#,
        r#""type":"text""#,
    ),
    ("an unknown type", r#""type":"amount""#, r#""type":"sum""#),
    ("an unknown row", r#""key":"to_name""#, r#""key":"title""#),
    (
        "a row of another act",
        r#""key":"to_name""#,
        r#""key":"subject""#,
    ),
    ("a code outside of the list", "\"confirmed\"", "\"right\""),
    (
        "a label in a row",
        r#""key":"name_check""#,
        r#""key":"name_check","label":"Name""#,
    ),
    ("another version", r#""v":"1""#, r#""v":"2""#),
    ("no version", r#","v":"1""#, ""),
    (
        "an unknown member at the end",
        r#","v":"1""#,
        r#","v":"1","z":"1""#,
    ),
    (
        "an unknown member at the start",
        r#""act":"#,
        r#""a":"title","act":"#,
    ),
    (
        "an unknown member after the rows",
        r#","until""#,
        r#","rows_":"x","until""#,
    ),
    (
        "a hash where the act has none",
        r#""ref":"#,
        r#""hash":"47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFU","ref":"#,
    ),
    ("a reference to another entity", "qte_", "lac_"),
    ("a reference that the act does not have", "qte_", "mnd_"),
    ("a line break in a name", "Abebe Bikila", r"Abebe\nBikila"),
    (
        "another direction of writing",
        "Abebe Bikila",
        "Abebe \u{202e}Bikila",
    ),
    ("a letter in two parts", "Abebe Bikila", "Abe\u{301}be"),
    (
        "marks of a letter in another order",
        "Abebe Bikila",
        "Ad\u{e9}bo\u{300}\u{323}w\u{e1}l\u{e9}",
    ),
    ("a character that is not assigned", "Abebe", "Abebe\u{378}"),
    ("a mark at the start of a name", "Abebe", "\u{301}Abebe"),
    ("an end that is no instant", "04.120Z", "04Z"),
];

/// Name, refusal and text of each.
pub fn wrong_contents() -> Vec<(String, Refusal, String)> {
    let right = content(&payment(), &binding(QUOTE), Channel::App)
        .and_then(|content| content.write())
        .unwrap();
    let mut all = Vec::new();
    for (changes, refusal) in [(FORM, Refusal::Form), (CONTENT, Refusal::Content)] {
        for (name, from, to) in changes {
            let changed = right.replacen(from, to, 1);
            assert_ne!(changed, right, "{name}");
            all.push(((*name).to_owned(), refusal, changed));
        }
    }
    let inside = right.trim_start_matches('{').trim_end_matches('}');
    let (first, rest) = inside.split_once(',').unwrap();
    let amount = r#"{"key":"amount","type":"amount","value":"500.00 ETB"},"#;
    let account = r#"{"key":"to_account","type":"phone","value":"+251911223344"},"#;
    let total = r#",{"key":"total","type":"amount","value":"505.00 ETB"}"#;
    let more = [
        (
            "members in another order",
            Refusal::Form,
            format!("{{{rest},{first}}}"),
        ),
        (
            "rows in a row",
            Refusal::Form,
            r#"{"rows":[{"rows":[]}]}"#.to_owned(),
        ),
        (
            "no rows",
            Refusal::Form,
            r#"{"act":"sign_in","v":"1"}"#.to_owned(),
        ),
        (
            "a missing row",
            Refusal::Content,
            right.replacen(amount, "", 1),
        ),
        (
            "charges without a total",
            Refusal::Content,
            right.replacen(total, "", 1),
        ),
        (
            "a row twice",
            Refusal::Content,
            right.replacen(amount, &amount.repeat(2), 1),
        ),
        (
            "rows in another order",
            Refusal::Content,
            right.replacen(
                &format!("{amount}{account}"),
                &format!("{account}{amount}"),
                1,
            ),
        ),
        (
            "too long",
            Refusal::Size,
            right.replacen("Abebe", &"A".repeat(8192), 1),
        ),
    ];
    for (name, refusal, text) in more {
        assert_ne!(text, right, "{name}");
        all.push((name.to_owned(), refusal, text));
    }
    all
}
