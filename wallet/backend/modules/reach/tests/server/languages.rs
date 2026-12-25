// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The offered languages and what is said once.

use kit_contract::{Caller, Code, Language};
use kit_money::{Currency, Money};
use reach::format::{DateOrder, Formats, amount, date, phone};
use reach::languages::{chain, chosen, effective};
use reach::{GetLanguagesRequest, ReachApi, ReachError, op};

use crate::world::{PERSON, Settings, World, call_of, module};

// Verifies: RCH-007. A language that is not offered is refused or replaced by the first.
#[tokio::test]
async fn a_language_that_is_not_offered_falls_back_and_is_told_once() {
    let entries = Settings::usual().languages;
    assert_eq!(chosen(&entries, "xx"), Err(ReachError::LanguageNotOffered));
    let (used, other) = effective(&entries, "xx").unwrap();
    assert_eq!((used.code.as_str(), other), ("en", true));
    assert_eq!(effective(&[], "en"), None);
    assert_eq!(chain(&entries, "fr-XX"), ["fr-XX", "fr", "en"]);
    let world = World::new().await;
    let module = module(Settings::usual());
    let party = PERSON.parse().unwrap();
    let language = Language::parse("xx").unwrap();
    let ctx = &mut world.context();
    assert!(module.tell_fallback(ctx, party, &language).await.unwrap());
    assert!(!module.tell_fallback(ctx, party, &language).await.unwrap());
}

// Verifies: RCH-002.
// Example: RCH-002/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_missing_text_is_announced_once_a_day() {
    let world = World::new().await;
    let module = module(Settings::usual());
    let key = Code::parse("sent").unwrap();
    let language = Language::parse("fr").unwrap();
    let (mut first, mut second) = (world.context(), world.context());
    let (first, second) = tokio::join!(
        module.translation_missing(&mut first, &key, &language),
        module.translation_missing(&mut second, &key, &language),
    );
    assert_ne!(first.unwrap(), second.unwrap());
    assert_eq!(world.count("SELECT count(*) FROM reach.kit_outbox"), 1);
}

// Verifies: RCH-007. Settings that offer nothing, a language twice or a parent that is not
// offered stop the answer.
#[tokio::test]
async fn broken_language_settings_stop() {
    let world = World::new().await;
    let admitted = call_of::<op::GetLanguages>(Caller::Public, 1, false);
    let good = Settings::usual().languages;
    let mut orphan = good.clone();
    orphan[0].parent = Some("de".to_owned());
    for languages in [Vec::new(), [good.clone(), good.clone()].concat(), orphan] {
        let settings = Settings {
            languages,
            ..Settings::usual()
        };
        let request = GetLanguagesRequest {};
        let ctx = &mut world.context();
        let answer = module(settings)
            .get_languages(ctx, &admitted, request)
            .await;
        assert!(answer.is_err());
    }
}

// Verifies: RCH-004. Amounts stay whole minor units; only their writing changes.
#[test]
fn amounts_dates_and_numbers_are_written_by_the_formats() {
    let currency = Currency::parse("ETB").unwrap();
    let money = |text: &str| Money::from_decimal_text(currency, text).unwrap();
    let plain = Formats::default();
    assert_eq!(amount(money("1234567.50"), &plain), "ETB\u{a0}1,234,567.50");
    assert_eq!(amount(money("-0.05"), &plain), "ETB\u{a0}-0.05");
    let other = Formats {
        decimal: ',',
        group: Some('.'),
        later_group: 2,
        date_order: DateOrder::Ymd,
        date_separator: '-',
        phone_groups: vec![2, 3],
        ..plain.clone()
    };
    assert_eq!(amount(money("1234567.50"), &other), "ETB\u{a0}12.34.567,50");
    assert_eq!(date(2027, 9, 12, &plain), "12/09/2027");
    assert_eq!(date(2027, 9, 12, &other), "2027-09-12");
    let written = phone("+251911234567", 3, &other);
    assert_eq!(written, "+251\u{a0}91\u{a0}123\u{a0}4567");
    assert_eq!(phone("0911", 3, &other), "0911");
}
