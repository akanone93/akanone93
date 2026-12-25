// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The code of a till: written and read, with every deviation refused.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use kit_ids::{
    CodeError, CodeForm, FixedClock, IdError, Instant, MAX_CODE_BYTES, PaymentLinkId, QrCodeId,
    ScannedCode, SeededRandom, ShortNumber, TillPayment, TillPicture, TillTarget, WebBase,
};
use kit_money::{Currency, Money};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};

/// The merchant code of the published examples of the `EMVCo` format, made for another scheme.
const PUBLISHED: &str = "00020101021229300012D156000000000510A93FO3230Q\
    31280012D15600000001030812345678520441115802CN5914BEST TRANSPORT6007BEIJING\
    64200002ZH0104最佳运输0202北京540523.7253031565502016233030412340603***0708A6008667\
    0902ME91320016A0112233449988770708123456786304A13A";

const POSTER: &str = "000201010211\
    2659\
    0021et.examplebank.wallet\
    0130qrc_01maeggthre4hr000028t5cy4g\
    5204541153032305802ET5911Shoe corner6011Addis Ababa";

fn base() -> WebBase {
    WebBase::parse("https://wallet.examplebank.et/c/").unwrap()
}

fn read(text: &str) -> Result<ScannedCode, CodeError> {
    ScannedCode::read(text, &[CodeForm::Till], &base())
}

/// The check of the format, calculated in another way than in the crate: by a division of bits.
fn with_check(text: &str) -> String {
    let text = format!("{text}6304");
    let mut bits: Vec<bool> = text
        .bytes()
        .chain([0, 0])
        .flat_map(|byte| (0..8).rev().map(move |place| byte >> place & 1 == 1))
        .collect();
    for bit in bits.iter_mut().take(16) {
        *bit = !*bit;
    }
    for place in 0..bits.len() - 16 {
        if bits[place] {
            for distance in [0, 4, 11, 16] {
                bits[place + distance] = !bits[place + distance];
            }
        }
    }
    let rest = bits[bits.len() - 16..]
        .iter()
        .fold(0_u32, |rest, bit| rest * 2 + u32::from(*bit));
    format!("{text}{rest:04X}")
}

fn poster(seed: u64) -> TillPicture {
    let random = SeededRandom::new(seed);
    let clock = FixedClock::new(Instant::from_unix_millis(1_000_000).unwrap());
    TillPicture {
        target: TillTarget::QrCode(QrCodeId::new(&clock, &random)),
        national: Vec::new(),
        category: "5411".to_owned(),
        country: "ET".to_owned(),
        name: "Shoe corner".to_owned(),
        town: "Addis Ababa".to_owned(),
        payment: TillPayment::Poster(Currency::parse("ETB").unwrap()),
        till: Some(ShortNumber::new(&random, 7).unwrap()),
    }
}

fn once(units: i64, currency: &str, reference: &str) -> TillPayment {
    let amount = Money::new(Currency::parse(currency).unwrap(), units);
    TillPayment::Once {
        amount: amount.require_positive().unwrap(),
        reference: reference.to_owned(),
    }
}

// Verifies: ARC-057.
#[test]
fn a_poster_holds_the_objects_of_the_document() {
    let picture = poster(1);
    let (TillTarget::QrCode(id), Some(till)) = (picture.target, &picture.till) else {
        unreachable!("made above");
    };
    let objects = format!(
        "000201010211\
         26590021et.examplebank.wallet0130{id}\
         5204541153032305802ET5911Shoe corner6011Addis Ababa62110707{}",
        till.digits()
    );
    let text = picture.write(&base()).unwrap();
    assert_eq!(text, with_check(&objects));
    assert_eq!(read(&text), Ok(ScannedCode::Till(picture.target)));
}

// Verifies: ARC-057.
#[test]
fn a_code_of_one_payment_holds_amount_and_reference() {
    let clock = FixedClock::new(Instant::from_unix_millis(1_000_000).unwrap());
    let link = PaymentLinkId::new(&clock, &SeededRandom::new(3));
    for (units, currency, written) in [
        (8_000, "ETB", "53032305405".to_owned() + "80.00"),
        (500, "RWF", "53036465403500".to_owned()),
        (1_005, "KWD", "530341454051.005".to_owned()),
    ] {
        let picture = TillPicture {
            target: TillTarget::PaymentLink(link),
            payment: once(units, currency, "A-17"),
            till: None,
            ..poster(1)
        };
        let text = picture.write(&base()).unwrap();
        assert!(text.starts_with("000201010212"), "{text}");
        assert!(text.contains(&format!("{written}5802ET")), "{text}");
        assert!(text.contains("62080504A-176304"), "{text}");
        assert_eq!(read(&text), Ok(ScannedCode::Till(picture.target)));
    }
}

// Verifies: ARC-057.
#[test]
fn templates_of_the_national_scheme_are_written_in_order() {
    let mut picture = poster(1);
    let template = |name: &str| format!("0004{name}");
    picture.national = vec![(28, template("b.et")), (27, template("a.et"))];
    let text = picture.write(&base()).unwrap();
    assert!(text.contains("27080004a.et28080004b.et5204"), "{text}");
    assert_eq!(read(&text), Ok(ScannedCode::Till(picture.target)));
    for national in [
        vec![(26, template("a.et"))],
        vec![(52, template("a.et"))],
        vec![(27, template("a.et")), (27, template("b.et"))],
        vec![(27, "a.et".to_owned())],
        vec![(27, String::new())],
    ] {
        let picture = TillPicture {
            national,
            ..poster(1)
        };
        assert_eq!(picture.write(&base()), Err(IdError::Malformed));
    }
}

// Verifies: ARC-057.
#[test]
fn a_picture_that_the_format_cannot_hold_is_refused() {
    let refused = |change: &dyn Fn(&mut TillPicture), why| {
        let mut picture = poster(1);
        change(&mut picture);
        assert_eq!(picture.write(&base()), Err(why), "{picture:?}");
    };
    refused(&|p| p.category = "541".to_owned(), IdError::Malformed);
    refused(&|p| p.category = "54a1".to_owned(), IdError::Malformed);
    refused(&|p| p.country = "et".to_owned(), IdError::Malformed);
    refused(&|p| p.country = "ETH".to_owned(), IdError::Malformed);
    refused(&|p| p.name = "a".repeat(26), IdError::Length);
    refused(&|p| p.name = String::new(), IdError::Length);
    refused(&|p| p.name = "ጫማ".to_owned(), IdError::Malformed);
    refused(&|p| p.town = "a".repeat(16), IdError::Length);
    refused(&|p| p.town = "a\nb".to_owned(), IdError::Malformed);
    refused(
        &|p| p.payment = once(1, "ETB", &"a".repeat(26)),
        IdError::Length,
    );
    refused(&|p| p.payment = once(i64::MAX, "ETB", "a"), IdError::Length);
    let points = Currency::parse_points("XPA").unwrap();
    refused(
        &|p| p.payment = TillPayment::Poster(points),
        IdError::Malformed,
    );
    let long = WebBase::parse("https://wallet.of-a-bank-with-a-long-name.example/").unwrap();
    assert_eq!(poster(1).write(&long), Err(IdError::Length));
    let mut picture = poster(1);
    picture.national = (27..=32)
        .map(|n| (n, format!("0095{}", "a".repeat(95))))
        .collect();
    assert_eq!(picture.write(&base()), Err(IdError::Length));
}

// Verifies: ARC-057.
#[test]
fn a_wrong_length_a_second_object_or_a_wrong_check_is_refused() {
    let good = with_check(POSTER);
    assert!(read(&good).is_ok(), "{:?}", read(&good));
    let last = good.len() - 1;
    let mut other_check = good.clone();
    other_check.replace_range(last.., if good.ends_with('0') { "1" } else { "0" });
    let mut bad = vec![
        other_check,
        good.replace("corner", "cornet"),
        format!("{good}0"),
        good[..last].to_owned(),
        POSTER.to_owned(),
        "00".to_owned(),
        "000201".to_owned(),
        PUBLISHED.replace("A13A", "a13a"),
    ];
    for text in [
        POSTER.replace("5911", "5912"),
        POSTER.replace("5911", "5910"),
        POSTER.replace("5911", "59+1"),
        POSTER.replace("6011Addis Ababa", "6000"),
        POSTER.replace("6011Addis Ababa", "6099Addis Ababa"),
        format!("{POSTER}6011Addis Ababa"),
        format!("{POSTER}2604abcd"),
        format!("{POSTER}6304ABCD"),
        format!("{POSTER}620"),
        POSTER.replace("000201", "000202"),
        POSTER.replace("010211", "010213"),
        POSTER.replacen("000201", "", 1),
        POSTER.replace("0130qrc_", "0130mov_"),
        POSTER.replace("0130qrc_", "0130QRC_"),
        POSTER.replace("0130qrc_01ma", "0129qrc_01m"),
        POSTER.replace("0130qrc_", "0230qrc_"),
        POSTER.replace("0021et.", "0022et."),
    ] {
        assert_ne!(text, POSTER);
        bad.push(with_check(&text));
    }
    for text in bad {
        assert_eq!(read(&text), Err(CodeError::Unknown), "{text}");
    }
    let long = format!("0002010102{}", "1".repeat(MAX_CODE_BYTES));
    assert_eq!(read(&long), Err(CodeError::TooLong));
}

// Verifies: ARC-057.
#[test]
fn objects_that_the_reader_does_not_know_are_accepted() {
    for more in ["0204abcd", "64200002ZH0104最佳运输0202北京", "9905hello"] {
        let text = with_check(&format!("{POSTER}{more}"));
        assert!(matches!(read(&text), Ok(ScannedCode::Till(_))), "{text}");
    }
    // Neither name nor amount of the picture is given on.
    let id = "qrc_01maeggthre4hr000028t5cy4g";
    let told = with_check(&POSTER.replace("5802ET", "54039995802ET"));
    let target = TillTarget::QrCode(QrCodeId::parse(id).unwrap());
    assert_eq!(read(&told), Ok(ScannedCode::Till(target)));
}

// Verifies: ARC-057.
#[test]
fn a_code_of_another_institution_or_page_is_told_apart_from_rubbish() {
    assert_eq!(read(PUBLISHED), Err(CodeError::OtherInstitution));
    let other = with_check(&POSTER.replace("et.examplebank", "et.examplebunk"));
    assert_eq!(read(&other), Err(CodeError::OtherInstitution));
    let own = with_check(POSTER);
    for text in [PUBLISHED, &other, &own] {
        let send = ScannedCode::read(text, &[CodeForm::Receive], &base());
        assert_eq!(send, Err(CodeError::NotAccepted), "{text}");
    }
    let damaged = PUBLISHED.replace("A13A", "A13B");
    let send = ScannedCode::read(&damaged, &[CodeForm::Receive], &base());
    assert_eq!(send, Err(CodeError::Unknown));
}

// Verifies: ARC-057.
#[test]
fn the_web_name_is_the_host_in_reverse_order() {
    for base in [
        "https://wallet.examplebank.et/",
        "https://Wallet.ExampleBank.ET/c/",
        "https://wallet.examplebank.et:8443/c/",
    ] {
        let text = poster(1).write(&WebBase::parse(base).unwrap()).unwrap();
        assert!(text.contains("0021et.examplebank.wallet01"), "{text}");
    }
}

proptest! {
    #![proptest_config(Config {
        rng_seed: RngSeed::Fixed(10),
        failure_persistence: None,
        ..Config::default()
    })]

    // Verifies: ARC-057.
    #[test]
    fn every_picture_is_read_as_its_target(
        seed: u64, name in "[ -~]{1,25}", town in "[ -~]{1,15}", units in 1_i64..=9_999_999_999,
        reference in "[ -~]{1,25}", one: bool,
    ) {
        let payment = once(units, "ETB", &reference);
        let mut picture = TillPicture { name, town, ..poster(seed) };
        if one {
            picture.payment = payment;
        }
        let text = picture.write(&base()).unwrap();
        prop_assert_eq!(&text, &with_check(&text[..text.len() - 8]));
        prop_assert_eq!(read(&text), Ok(ScannedCode::Till(picture.target)));
    }

    // Verifies: ARC-057.
    #[test]
    fn a_changed_character_is_never_read(seed: u64, place: prop::sample::Index, other in "[ -~]") {
        let text = poster(seed).write(&base()).unwrap();
        let place = place.index(text.len());
        let mut changed = text.clone();
        changed.replace_range(place..=place, &other);
        prop_assume!(changed != text);
        prop_assert!(read(&changed).is_err());
    }

    // Verifies: ARC-057.
    #[test]
    fn arbitrary_text_never_breaks_the_reader(
        text in "000201([0-9]{2}(0[1-9]|1[0-9]).{0,20}){0,20}",
    ) {
        let _ = read(&text);
        let _ = read(&with_check(&text));
    }
}
