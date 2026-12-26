// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! No free text leaves the module (`INS-062`): every text of a declared answer or event is a
//! code of a closed list, an identifier, a day, a time or a masked receiver.

use std::collections::BTreeSet;

use insights::{FACTOR_CODES, OPERATIONS, TREE, TipKind, TipRule, TipRules};
use jiff::civil::Date;
use kit_contract::testing::{Ask, PERSON};
use serde_json::{Value, json};

use crate::consent::request;
use crate::interface::situation;
use crate::world::World;

/// What a text of the module may be.
#[derive(Clone, Copy)]
enum Text {
    Category,
    OneOf(&'static [&'static str]),
    Tip,
    Identifier,
    /// A party that the customer paid, or a keyed hash of an outside receiver.
    Receiver,
    Day,
    Instant,
    Number,
}

/// Every text field of the answers and events. A new one stops the tests until it is here.
fn kind(field: &str) -> Option<Text> {
    Some(match field {
        "category" => Text::Category,
        "calculated" => Text::OneOf(&["categories", "spending_views", "budgets"]),
        "data_used" => Text::OneOf(&["account_history"]),
        "consent_purpose" => Text::OneOf(&["insights"]),
        "missing" => Text::OneOf(&["balance", "schedules", "bills", "lending"]),
        "factor_codes" => Text::OneOf(&FACTOR_CODES),
        "tip_codes" | "tip_code" => Text::Tip,
        "id" | "entry_id" | "budget_id" | "recurring_id" | "party_id" | "account_id" => {
            Text::Identifier
        }
        "receiver_key" => Text::Receiver,
        "booked_on" | "period_start" | "period_end" | "last_date" | "next_date" | "date"
        | "month" | "comparable_from" | "available_from" => Text::Day,
        // `as_of` is the day of a score and the time of a history.
        "as_of" | "made_at" => Text::Instant,
        "etag" | "next_page_token" => Text::Number,
        _ => return None,
    })
}

fn formed(text: &str, extra: &str) -> bool {
    !text.is_empty()
        && text.len() <= 100
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

fn identifier(text: &str) -> bool {
    let uuid = text.len() == 36 && text.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    // `pty_` and the like: a prefix and 26 characters.
    let typed = text
        .split_once('_')
        .is_some_and(|(prefix, rest)| prefix.len() == 3 && rest.len() == 26 && formed(rest, ""));
    uuid || typed
}

fn holds(text: &str, of: Text) -> bool {
    match of {
        Text::Category => TREE.iter().any(|(main, subs)| {
            text == *main
                || text
                    .split_once('.')
                    .is_some_and(|(m, s)| m == *main && subs.contains(&s))
        }),
        Text::OneOf(list) => list.contains(&text),
        Text::Tip => tip_rules().rules.iter().any(|rule| rule.code == text),
        Text::Identifier => identifier(text),
        Text::Receiver => {
            let hashed = text.strip_prefix("h.").is_some_and(|hash| {
                hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit())
            });
            hashed || (text.starts_with("pty_") && identifier(text))
        }
        Text::Day => text.parse::<Date>().is_ok(),
        Text::Instant => text.parse::<Date>().is_ok() || text.parse::<jiff::Timestamp>().is_ok(),
        Text::Number => text.chars().all(|c| c.is_ascii_digit()) || formed(text, "_-."),
    }
}

fn tip_rules() -> TipRules {
    TipRules {
        rules: ["tip.recurring", "tip.budget_food"]
            .map(|code| TipRule {
                code: code.to_owned(),
                kind: TipKind::ManyRecurring { at_least: 1 },
            })
            .to_vec(),
    }
}

/// The text fields of the messages that leave the module, as the `.proto` files declare them.
fn declared(proto: &str) -> BTreeSet<String> {
    let mut leaves = false;
    let mut found = BTreeSet::new();
    for line in proto.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("message ") {
            leaves = !rest.trim_end_matches([' ', '{', '}']).ends_with("Request");
        }
        let line = line
            .trim_start_matches("repeated ")
            .trim_start_matches("optional ");
        if let Some(rest) = line.strip_prefix("string ").filter(|_| leaves) {
            found.insert(rest.split(' ').next().unwrap().to_owned());
        }
    }
    found
}

// Verifies: INS-062.
#[test]
fn every_declared_text_has_a_closed_form() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../proto/wallet/v1");
    for file in ["insights.proto", "insights_events.proto"] {
        let proto = std::fs::read_to_string(format!("{folder}/{file}")).unwrap();
        let fields = declared(&proto);
        assert!(!fields.is_empty(), "{file}");
        for field in fields {
            assert!(kind(&field).is_some(), "{file}: what is `{field}`?");
        }
        // No bytes of its own: the one file is checked below.
        assert!(!proto.contains("  bytes "), "{file}");
    }
}

fn snake(name: &str) -> String {
    name.chars()
        .flat_map(|c| {
            let gap = c.is_ascii_uppercase().then_some('_');
            gap.into_iter().chain([c.to_ascii_lowercase()])
        })
        .collect()
}

/// Judges every text below `value`, and gives how many there were.
fn walk(field: &str, value: &Value, faults: &mut Vec<String>) -> usize {
    match value {
        Value::Array(all) => all.iter().map(|one| walk(field, one, faults)).sum(),
        Value::Object(all) => all
            .iter()
            .map(|(name, one)| walk(&snake(name), one, faults))
            .sum(),
        Value::String(text) => {
            let good = match field {
                // Enumerations, money and the head of the file.
                "state" | "source" | "period" | "direction" => {
                    text.starts_with("INSIGHT_") && formed(text, "_")
                }
                "currency_code" => text.len() == 3 && formed(text, ""),
                "minor_units" => text.parse::<i64>().is_ok(),
                "kind" => text == "insight_export",
                "media_type" => text == "text/csv",
                "size_bytes" => text.parse::<u64>().is_ok(),
                "sha256" => text.len() == 64 && formed(text, ""),
                // Decoded and judged cell by cell.
                "content" => true,
                _ => kind(field).is_some_and(|of| holds(text, of)),
            };
            if !good {
                faults.push(format!("{field}: {text}"));
            }
            1
        }
        _ => 0,
    }
}

fn decoded(base64: &str) -> String {
    const DIGITS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut word, mut bits, mut out) = (0_u32, 0_u32, Vec::new());
    for c in base64.chars().filter(|c| *c != '=') {
        word = ((word << 6) | u32::try_from(DIGITS.find(c).unwrap()).unwrap()) & 0x00ff_ffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((word >> bits) & 255).unwrap());
        }
    }
    String::from_utf8(out).unwrap()
}

/// Every cell of the export, under its column.
fn file_holds(csv: &str) {
    let mut lines = csv.lines();
    let head = lines.next().unwrap().split(',').collect::<Vec<_>>();
    let mut rows = 0;
    for line in lines {
        rows += 1;
        for (column, cell) in head.iter().zip(line.split(',')) {
            let good = match *column {
                "booked_on" => holds(cell, Text::Day),
                "entry_id" => holds(cell, Text::Identifier),
                "category" => holds(cell, Text::Category),
                "direction" => ["in", "out"].contains(&cell),
                "currency" => cell == "XAF",
                "amount_minor" => cell.parse::<i64>().is_ok(),
                "state" => ["pending", "completed", "failed"].contains(&cell),
                "kind" => ["plain", "cash", "own", "undo"].contains(&cell),
                "receiver" => cell.is_empty() || holds(cell, Text::Receiver),
                _ => false,
            };
            assert!(good, "{column}: {cell}");
        }
    }
    assert!(rows > 0, "an export without a row proves nothing");
}

async fn answer(world: &World, name: &str, key: u32) -> Value {
    let (kind, body) = request(name);
    let ask = Ask::new(
        kit_contract::Operation::find(OPERATIONS, name).unwrap(),
        kind,
    )
    .unwrap();
    let done = world.call_as(&ask, name, key, body).await;
    assert!(done.is_ok(), "{name}: {done:?}");
    done.unwrap()
}

// Verifies: INS-062.
#[tokio::test(flavor = "multi_thread")]
async fn every_text_of_every_answer_and_event_is_of_its_closed_form() {
    let mut faults = Vec::new();
    let mut seen = 0;
    let explanation = situation("no consent").await;
    let shown = answer(&explanation, "GetOverview", 1).await;
    seen += walk("", &shown, &mut faults);
    // The recalculation is asked last: until it is done no sum is shown.
    let mut names: Vec<&str> = OPERATIONS.iter().map(|o| o.name).collect();
    names.sort_by_key(|name| *name == "Recalculate");
    for (key, name) in (10..).zip(names) {
        // Each on its own ground, so no change of one hides the answer of another.
        let world = situation("").await.changed(|s| s.tip_rules = tip_rules());
        let shown = answer(&world, name, key).await;
        if name == "Export" {
            file_holds(&decoded(shown["part"]["content"].as_str().unwrap()));
        }
        seen += walk("", &shown, &mut faults);
        let events =
            world.one("SELECT coalesce(json_agg(data::json), '[]') FROM insight.kit_outbox");
        seen += walk("", &serde_json::from_str(&events).unwrap(), &mut faults);
    }
    assert!(seen > 100, "{seen}");
    assert_eq!(faults, Vec::<String>::new());
    let mut wrong = Vec::new();
    walk(
        "",
        &json!({ "category": "You spend too much", "note": "x", "partyId": PERSON }),
        &mut wrong,
    );
    assert_eq!(wrong.len(), 2, "{wrong:?}");
}
