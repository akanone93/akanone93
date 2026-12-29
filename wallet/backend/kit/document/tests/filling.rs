// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A form says everything that the content says, or nothing.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::string_slice,
    clippy::arithmetic_side_effects,
    reason = "a failed step stops the test; it knows the shape of its data"
)]

use kit_document::{Block, Field, Form, FormFault, House, Look, Mark, Part, Shape};
use kit_money::Instant;
use serde_json::{Value, json};

const FORM: Form = Form {
    name: "test",
    look: Look::Sheet,
    parts: &[
        Part::Fields(&[
            Field::new("name", Shape::Text),
            Field::new("state", Shape::Word),
            Field::new("sum", Shape::Minor).at("offer.sum"),
            Field::new("rate", Shape::Percent),
            Field::new("count", Shape::Thousandths),
            Field::new("day", Shape::Day),
            Field::new("made", Shape::Moment),
            Field::new("note", Shape::Text).maybe(),
        ]),
        Part::Table(
            "lines",
            &[
                Field::new("text", Shape::Text).share(5),
                Field::new("amount", Shape::Amount),
                Field::new("other", Shape::Money).maybe(),
            ],
        ),
        Part::Code,
    ],
    unprinted: &["offer.id", "lines.id"],
};

/// Words that are their own keys, but for the two formats and what is missing on purpose.
fn keys(key: &str) -> Option<String> {
    match key {
        "paper.format.day" => Some("{day}/{month}/{year}".to_owned()),
        "paper.format.decimal" => Some(",".to_owned()),
        key if key.ends_with(".unheard") => None,
        key => Some(key.to_owned()),
    }
}

fn content() -> Value {
    json!({"name": "A", "state": "active", "currency": "ETB", "rate": 98_500, "count": "1500", "note": null,
        "day": "2026-12-01", "made": 1_796_160_000_000_i64, "offer": {"id": "x", "sum": -5},
        "lines": [{"id": 1, "text": "one", "amount": "-1234.50"},
            {"text": "two", "amount": "0.00", "other": {"currencyCode": "RWF", "minorUnits": "7"}}]})
}

fn fill(content: &Value) -> Result<kit_document::Paper, FormFault> {
    let house = House {
        issuer: "Example",
        colour: [0; 3],
        offset_seconds: 10_800,
        language: "en",
        right_to_left: false,
        words: &keys,
    };
    let mark = Mark {
        address: "https://pay.example/v/1",
        short: "7KQ2",
    };
    let made = Instant::parse("2026-12-01T09:15:04.120Z").unwrap();
    FORM.fill(content, &house, made, Some(mark))
}

#[test]
fn values_are_written_as_the_language_writes_them() {
    let paper = fill(&content()).unwrap();
    let Some(Block::Pairs(pairs)) = paper.blocks.first() else {
        panic!("no pairs");
    };
    let values: Vec<&str> = pairs.iter().map(|[_, value]| &**value).collect();
    let made = Instant::from_unix_millis(1_796_160_000_000 + 10_800_000).unwrap();
    let made = made.to_string();
    let (day, time) = (&made[8..10], &made[11..16]);
    let made = format!("{day}/{}/{} {time}", &made[5..7], &made[..4]);
    let state = "paper.test.state.active";
    assert_eq!(
        values,
        [
            "A",
            state,
            "ETB -0,05",
            "9,85 %",
            "1,5",
            "01/12/2026",
            &*made
        ]
    );
    let Some(Block::Table { rows, .. }) = paper.blocks.get(1) else {
        panic!("no table");
    };
    let rows: Vec<String> = rows.iter().map(|row| row.join("|")).collect();
    assert_eq!(rows, ["one|-1234,50|", "two|0,00|RWF 7"]);
}

#[test]
fn nothing_is_left_out_in_silence() {
    let changed = |at: &str, value: Value| {
        let mut content = content();
        *content.pointer_mut(at).unwrap() = value;
        fill(&content)
    };
    let value = |at: &str| Err(FormFault::Value(at.to_owned()));
    assert_eq!(changed("/name", Value::Null), value("name"));
    assert_eq!(changed("/name", json!(" ")), value("name"));
    assert_eq!(changed("/offer/sum", json!("5")), value("offer.sum"));
    assert_eq!(changed("/lines/0/amount", json!(5)), value("amount"));
    assert_eq!(changed("/lines/0/amount", json!("1.005")), value("amount"));
    assert_eq!(changed("/day", json!("1 December")), value("day"));
    assert_eq!(changed("/lines", json!({})), value("lines"));
    assert_eq!(changed("/currency", json!("nothing")), value("offer.sum"));
    assert_eq!(changed("/state", json!("../secret")), value("state"));
    let word = Err(FormFault::Word("paper.test.state.unheard".to_owned()));
    assert_eq!(changed("/state", json!("unheard")), word);
    for (at, name) in [("", "fee"), ("/offer", "offer.fee"), ("/lines/1", "fee")] {
        let mut content = content();
        let place = content.pointer_mut(at).unwrap().as_object_mut().unwrap();
        place.insert("fee".to_owned(), json!(1));
        assert_eq!(fill(&content), Err(FormFault::Unknown(name.to_owned())));
    }
    assert_eq!(changed("/name", json!("two\nlines")), Err(FormFault::Paper));
}
