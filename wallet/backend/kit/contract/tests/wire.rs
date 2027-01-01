// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading and writing of messages: what is refused, and that nothing is lost.

#![allow(clippy::unwrap_used)]

use kit_contract::{
    Base64, Code, Decimal, Duration, EntityRef, Hash, Language, MAX_ITEMS, Misfit, PersonalText,
    Rule, Token, UuidText, Value, WebAddress, Wire,
};
use kit_errors::{Failure, Value as Shown};
use kit_ids::{Instant, MandateId, MerchantId, WalletId};
use kit_money::{Currency, Money, Ppm, Rate};
use proptest::prelude::*;
use serde_json::json;

kit_contract::codes! {
    /// A state.
    pub enum State {
        /// Open.
        Open = "STATE_OPEN", "open";
        /// Closed.
        Closed = "STATE_CLOSED", "closed";
    }
}

kit_contract::message! {
    /// A message with a field of every shape.
    pub struct Sample {
        /// Needed.
        wallet_id: WalletId,
        /// Needed.
        state: State,
        /// Can be absent.
        amount: Option<Money>,
        /// Can be empty.
        notes: Vec<Code>,
        /// Zero if absent.
        large_number: u64,
        /// Zero if absent.
        number: i32,
        /// No if absent.
        r#type: bool,
    }

    /// A message without fields.
    pub struct Empty {}
}

kit_contract::choice! {
    /// One of two.
    pub enum Pick {
        /// A number.
        Number(u32) = "a_number";
        /// A message.
        Sample(Sample) = "sample";
    }
}

const WALLET: &str = "wal_01jv000000e00800000000000a";

fn full() -> Value {
    json!({
        "walletId": WALLET, "state": "STATE_CLOSED", "largeNumber": "18446744073709551615",
        "amount": { "currencyCode": "XAF", "minorUnits": "-5" }, "notes": ["a", "b"],
        "number": -7, "type": true,
    })
}

// Verifies: ARC-007.
#[test]
fn a_message_is_read_and_written_without_loss() {
    let sample = Sample::read(full()).unwrap();
    assert_eq!(sample.large_number, u64::MAX);
    assert_eq!(sample.state.code(), "closed");
    assert_eq!(State::of("open"), Some(State::Open));
    assert_eq!(sample.write(), full());
    let short = json!({ "walletId": WALLET, "state": "STATE_OPEN" });
    assert_eq!(Sample::read(short.clone()).unwrap().write(), short);
    assert_eq!(Empty::read(json!({})).unwrap().write(), json!({}));
}

// Verifies: ARC-007.
#[test]
fn what_is_missing_unknown_or_malformed_is_refused_by_name() {
    let with = |name: &str, value: Value| {
        let mut all = full();
        all.as_object_mut().unwrap().insert(name.to_owned(), value);
        Sample::read(all).unwrap_err()
    };
    let mut without = full();
    without.as_object_mut().unwrap().remove("walletId");
    let missing = Sample::read(without).unwrap_err();
    let wanted = Misfit {
        field: "wallet_id",
        rule: Rule::Missing,
    };
    assert_eq!(missing, wanted);
    assert_eq!(with("wallet_id", json!(WALLET)).rule, Rule::Unknown);
    assert_eq!(with("walletId", Value::Null).rule, Rule::Form);
    for (name, value) in [
        ("state", json!("STATE_UNSPECIFIED")),
        ("state", json!("open")),
        ("state", json!(1)),
        ("largeNumber", json!(5)),
        ("largeNumber", json!("-1")),
        ("largeNumber", json!("007")),
        ("largeNumber", json!("+7")),
        ("number", json!("7")),
        ("number", json!(2_147_483_648_i64)),
        ("number", json!(1.5)),
        ("type", json!("true")),
        ("notes", json!("a")),
        ("notes", json!(vec!["a"; MAX_ITEMS + 1])),
        ("notes", json!(["a name"])),
    ] {
        let misfit = with(name, value.clone());
        assert_eq!(misfit.rule, Rule::Form, "{name}: {value}");
    }
    assert_eq!(
        with("amount", json!({ "minorUnits": "5" })).field,
        "currency_code"
    );
    let failure = Failure::from(missing);
    assert_eq!(failure.code().to_string(), "WLT-0002");
    assert_eq!(failure.values(), [("field", Shown::Field("wallet_id"))]);
}

// Verifies: ARC-007.
#[test]
fn a_choice_holds_exactly_one() {
    let zero = json!({ "aNumber": 0 });
    assert_eq!(Pick::read(zero.clone()).unwrap(), Pick::Number(0));
    assert_eq!(Pick::Number(0).write(), zero);
    for wrong in [
        json!({}),
        json!({ "aNumber": 1, "sample": full() }),
        json!({ "other": 1 }),
    ] {
        assert!(Pick::read(wrong).is_err());
    }
}

// Verifies: ARC-050, ARC-053.
#[test]
fn money_and_rates_have_one_form() {
    for (text, fits) in [
        (json!({ "currencyCode": "XAF" }), true),
        (json!({ "currencyCode": "XPA", "minorUnits": "3" }), true),
        (json!({ "currencyCode": "xaf", "minorUnits": "3" }), false),
        (json!({ "currencyCode": "XAF", "minorUnits": 3 }), false),
        (json!({ "currencyCode": "XAF", "minorUnits": "3.0" }), false),
        (json!({ "currencyCode": "XAF", "decimals": 2 }), false),
    ] {
        assert_eq!(Money::read(text.clone()).is_ok(), fits, "{text}");
    }
    assert!(Ppm::read(json!({ "value": -1 })).is_err());
    assert_eq!(Ppm::read(json!({ "value": 15000 })).unwrap().parts(), 15000);
    let end = "2026-12-01T00:00:00.000Z";
    let rate = json!({ "base": "KWD", "quote": "XAF", "value": "1950.125", "validUntil": end });
    assert_eq!(Rate::read(rate.clone()).unwrap().write(), rate);
    assert!(EntityRef::read(json!("xyz_01jv000000e00800000000000a")).is_err());
    assert!(EntityRef::read(json!("wal_01jv000000e0080000000000")).is_err());
}

// Verifies: LED-007.
#[test]
fn texts_keep_to_their_form() {
    for (text, fits) in [
        ("transfer:1", true),
        ("security/limits", true),
        ("", false),
        ("a name", false),
        ("ä", false),
        ("a\n", false),
    ] {
        assert_eq!(Code::parse(text).is_ok(), fits, "{text}");
    }
    assert!(Code::parse(&"a".repeat(100)).is_ok());
    assert!(Code::parse(&"a".repeat(101)).is_err());
    assert!(UuidText::parse("00000000-0000-4000-8000-000000000001").is_ok());
    assert!(UuidText::parse("00000000-0000-4000-8000-00000000000A").is_err());
    assert!(UuidText::parse("00000000000040008000000000000001").is_err());
    assert!(Hash::parse(&"a".repeat(64)).is_ok());
    assert!(Hash::parse(&"a".repeat(63)).is_err());
    assert!(Token::parse("abc=").is_ok());
    assert!(Token::parse("a b").is_err());
    for (text, fits) in [
        ("1.5", true),
        ("-0.1", true),
        ("01", false),
        ("1.", false),
        (".5", false),
    ] {
        assert_eq!(Decimal::parse(text).is_ok(), fits, "{text}");
    }
    for (text, fits) in [
        ("90 s", true),
        ("2 bd", true),
        ("90s", false),
        ("2 weeks", false),
    ] {
        assert_eq!(Duration::parse(text).is_ok(), fits, "{text}");
    }
    for (text, fits) in [
        ("am", true),
        ("en-GB", true),
        ("EN", false),
        ("e", false),
        ("en-", false),
    ] {
        assert_eq!(Language::parse(text).is_ok(), fits, "{text}");
    }
    for (text, fits) in [
        ("YWI=", true),
        ("YWI", false),
        ("Y===", false),
        ("Y W=", false),
    ] {
        assert_eq!(Base64::parse(text).is_ok(), fits, "{text}");
    }
    assert!(WebAddress::parse("https://a.example/x").is_ok());
    assert!(WebAddress::parse("http://a.example/x").is_err());
}

// Verifies: LED-007.
#[test]
fn a_message_shows_nothing_of_its_content() {
    let sample = Sample::read(full()).unwrap();
    assert_eq!(format!("{sample:?}"), "Sample { .. }");
    let text = PersonalText::read(json!("a person")).unwrap();
    assert_eq!(text.write(), json!("a person"));
    for wrong in [
        json!(""),
        json!("a\u{0}"),
        json!("a".repeat(1001)),
        json!(1),
    ] {
        assert!(PersonalText::read(wrong).is_err());
    }
}

proptest! {
    // Verifies: ARC-050.
    #[test]
    fn every_amount_comes_back(units in any::<i64>()) {
        let money = Money::new(Currency::parse("XAF").unwrap(), units);
        prop_assert!(Money::read(money.write()).unwrap() == money);
    }

    // Verifies: ARC-007.
    #[test]
    fn no_text_makes_the_reader_panic(text in ".*", number in any::<i64>()) {
        for value in [json!(text), json!(number), json!([text]), json!({ "walletId": text })] {
            let _ = Sample::read(value.clone());
            let _ = Pick::read(value.clone());
            let _ = Rate::read(value);
        }
    }
}

// Verifies: PMT-101.
#[test]
fn the_bytes_of_a_base64_text_are_read() {
    let all: Vec<u8> = (0..=255).collect();
    let text = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKissLS4vMDEyMzQ1Njc4OTo7PD0+P0BB\
                QkNERUZHSElKS0xNTk9QUVJTVFVWV1hZWltcXV5fYGFiY2RlZmdoaWprbG1ub3BxcnN0dXZ3eHl6e3x9fn+AgYKD\
                hIWGh4iJiouMjY6PkJGSk5SVlpeYmZqbnJ2en6ChoqOkpaanqKmqq6ytrq+wsbKztLW2t7i5uru8vb6/wMHCw8TF\
                xsfIycrLzM3Oz9DR0tPU1dbX2Nna29zd3t/g4eLj5OXm5+jp6uvs7e7v8PHy8/T19vf4+fr7/P3+/w==";
    assert_eq!(Base64::parse(text).unwrap().bytes(), all);
    for (text, bytes) in [("Zg==", "f"), ("Zm8=", "fo"), ("Zm9v", "foo")] {
        assert_eq!(Base64::parse(text).unwrap().bytes(), bytes.as_bytes());
    }
}

// Verifies: PMT-101.
#[test]
fn the_order_of_a_program_has_one_text_and_ends_within_a_day() {
    let order = UuidText::parse("00000000-0000-4000-8000-000000000001").unwrap();
    let until = Instant::parse("2026-12-01T09:05:00.000Z").unwrap();
    let signed = kit_contract::ProgramOrder {
        mandate: MandateId::parse("mnd_01m8qedc00e008000000000001").unwrap(),
        merchant: MerchantId::parse("mer_01m8qedc00e008000000000001").unwrap(),
        amount: Money::new(Currency::parse("ETB").unwrap(), 42_000),
        order: &order,
        until,
    };
    let text = concat!(
        r#"{"act":"program_payment","ref":"mnd_01m8qedc00e008000000000001","rows":["#,
        r#"{"key":"amount","type":"amount","value":"420.00 ETB"},"#,
        r#"{"key":"merchant","type":"code","value":"mer_01m8qedc00e008000000000001"},"#,
        r#"{"key":"order","type":"code","value":"00000000-0000-4000-8000-000000000001"}],"#,
        r#""until":"2026-12-01T09:05:00.000Z","v":"1"}"#
    );
    assert_eq!(signed.statement(), text);
    let times = [
        ("2026-12-01T09:04:59.999Z", true),
        ("2026-12-01T09:05:00.000Z", false),
        ("2026-12-01T09:05:00.001Z", false),
        ("2026-11-30T09:05:00.000Z", true),
        ("2026-11-30T09:04:59.999Z", false),
    ];
    for (now, counts) in times {
        assert_eq!(signed.counts(Instant::parse(now).unwrap()), counts, "{now}");
    }
}
