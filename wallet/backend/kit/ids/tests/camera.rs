// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Codes for a camera: every form round trips and every other text is refused.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use kit_class::Purpose;
use kit_ids::{
    CameraCode, CodeError, CodeForm, FixedClock, Instant, InstitutionCode, MAX_CODE_BYTES,
    PaymentLinkId, QrCodeId, RandomToken, ScannedCode, SeededRandom, WalletNumber, WebBase,
};
use kit_money::{Currency, Money, PositiveMoney};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};

struct Reading;

impl Purpose for Reading {
    fn name(&self) -> &'static str {
        "test"
    }
}

fn money(minor_units: i64, currency: &str) -> PositiveMoney {
    Money::new(Currency::parse(currency).unwrap(), minor_units)
        .require_positive()
        .unwrap()
}

/// The text of the picture.
fn written(code: &CameraCode) -> String {
    code.write(&base()).reveal_for(&Reading).clone()
}

const ALL: [CodeForm; 8] = [
    CodeForm::Till,
    CodeForm::Receive,
    CodeForm::Outlet,
    CodeForm::Payer,
    CodeForm::WebSignIn,
    CodeForm::InPerson,
    CodeForm::Receipt,
    CodeForm::PaymentLink,
];

fn base() -> WebBase {
    WebBase::parse("https://pay.example.test/c/").unwrap()
}

fn every_form(seed: u64) -> Vec<CameraCode> {
    let random = SeededRandom::new(seed);
    let clock = FixedClock::new(Instant::from_unix_millis(1_000).unwrap());
    let institution = InstitutionCode::parse("demo-1").unwrap();
    let token = || RandomToken::new(&random);
    let number = WalletNumber::new(&random);
    let receive = |amount| CameraCode::Receive {
        institution: institution.clone(),
        number: number.clone(),
        amount,
    };
    vec![
        receive(None),
        receive(Some(money(50_000, "ETB"))),
        CameraCode::Outlet {
            institution: institution.clone(),
            code: QrCodeId::new(&clock, &random),
        },
        CameraCode::Payer {
            institution: institution.clone(),
            token: token(),
        },
        CameraCode::WebSignIn {
            institution: institution.clone(),
            token: token(),
        },
        CameraCode::InPerson {
            institution: institution.clone(),
            token: token(),
        },
        CameraCode::Receipt(token()),
        CameraCode::PaymentLink(PaymentLinkId::new(&clock, &random)),
    ]
}

// Verifies: ARC-057.
// Example: ARC-057/a.
#[test]
fn the_receive_code_is_read_only_where_it_is_named() {
    let text = "WR:DEMO:471930582684:50000:ETB";
    let code = ScannedCode::read(text, &[CodeForm::Receive], &base()).unwrap();
    let ScannedCode::Own(code) = code else {
        panic!("not a code of this system");
    };
    assert_eq!(written(&code), text);
    let CameraCode::Receive { number, amount, .. } = code else {
        panic!("not a receive code");
    };
    let amount = amount.unwrap();
    assert_eq!(number.reveal_for(&Reading), "471930582684");
    assert_eq!(amount, money(50_000, "ETB"));
    let pay = [CodeForm::PaymentLink, CodeForm::Outlet];
    assert_eq!(
        ScannedCode::read(text, &pay, &base()),
        Err(CodeError::NotAccepted)
    );
}

// Verifies: ARC-057.
#[test]
fn unknown_forms_are_refused() {
    let token = "0".repeat(26);
    let bad = [
        String::new(),
        "https://evil.example.test/c/x".to_owned(),
        format!("https://pay.example.test.evil/c/{token}"),
        format!("https://pay.example.test/c/{token}?a=1"),
        "https://pay.example.test/c/".to_owned(),
        "wr:DEMO:471930582684".to_owned(),
        "WR:demo:471930582684".to_owned(),
        "WR:DE:471930582684".to_owned(),
        "WR:DEMO:471930582685".to_owned(),
        "WR:DEMO:4719 3058 2684".to_owned(),
        "WR:DEMO:471930582684:".to_owned(),
        "WR:DEMO:471930582684:500".to_owned(),
        "WR:DEMO:471930582684:0:ETB".to_owned(),
        "WR:DEMO:471930582684:050:ETB".to_owned(),
        "WR:DEMO:471930582684:-5:ETB".to_owned(),
        "WR:DEMO:471930582684:+5:ETB".to_owned(),
        "WR:DEMO:471930582684:9223372036854775808:ETB".to_owned(),
        "WR:DEMO:471930582684:500:etb".to_owned(),
        "WR:DEMO:471930582684:500:ZZZ".to_owned(),
        "WR:DEMO:471930582684:500:XPA".to_owned(),
        "WR:DEMO:471930582684:500:ETB:1".to_owned(),
        format!("WX:DEMO:{token}"),
        format!("WP:DEMO:{token}:1"),
        format!("WP:DEMO:{}", "8".repeat(26)),
        "WO:DEMO:qrc_00000000000000000000000000".to_owned(),
        " WP:DEMO:1".to_owned(),
    ];
    for text in bad {
        assert_eq!(
            ScannedCode::read(&text, &ALL, &base()),
            Err(CodeError::Unknown),
            "{text}"
        );
    }
    let long = "W".repeat(MAX_CODE_BYTES + 1);
    assert_eq!(
        ScannedCode::read(&long, &ALL, &base()),
        Err(CodeError::TooLong)
    );
}

// Verifies: ARC-057.
#[test]
fn only_a_plain_https_base_is_taken() {
    for text in [
        "http://a.test/",
        "https://a.test",
        "https:///x/",
        "https://u@a.test/",
        "https://a.test/?q=/",
        "https://a .test/",
    ] {
        assert!(WebBase::parse(text).is_err(), "{text}");
    }
}

// Verifies: ARC-091, SCR-161.
#[test]
fn debug_shows_no_number_and_no_secret() {
    for code in every_form(5) {
        let shown = format!("{code:?}");
        match code {
            CameraCode::Receive { number, .. } => {
                assert!(!shown.contains("50000") && !shown.contains("50_000"));
                assert!(!shown.contains(number.reveal_for(&Reading)));
            }
            CameraCode::Payer { token, .. } | CameraCode::Receipt(token) => {
                assert!(!shown.contains(token.reveal_for(&Reading)));
            }
            _ => {}
        }
    }
}

proptest! {
    #![proptest_config(Config {
        rng_seed: RngSeed::Fixed(8),
        failure_persistence: None,
        ..Config::default()
    })]

    // Verifies: ARC-057.
    #[test]
    fn every_form_round_trips(seed: u64) {
        for code in every_form(seed) {
            let text = written(&code);
            let others: Vec<CodeForm> = ALL.into_iter().filter(|f| *f != code.form()).collect();
            prop_assert_eq!(ScannedCode::read(&text, &others, &base()), Err(CodeError::NotAccepted));
            let read = ScannedCode::read(&text, &ALL, &base());
            prop_assert_eq!(read, Ok(ScannedCode::Own(code)));
        }
    }

    // Verifies: ARC-057.
    #[test]
    fn arbitrary_text_never_breaks_the_reader(text in "(W[ROPSIX]:|000201)?.{0,600}") {
        let _ = ScannedCode::read(&text, &ALL, &base());
    }
}
