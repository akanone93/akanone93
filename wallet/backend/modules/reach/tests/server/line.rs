// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The line of the operator, the page with a secret and the seal, against the simulator.

use proofs::Word as _;
use reach::ussd::{Alphabet, alphabet, asks_for_pin, fits, secret_page, units};

use crate::gateway::{Gateway, Refused, SecretStep, Stopped};
use crate::words::{amharic, english, payment, step, ussd_content};

const NUMBER: &str = "+251911000001";
const TO: &str = "+251911223344";

fn holds(all: &[Vec<u8>], digits: &[u8]) -> bool {
    all.iter()
        .any(|one| one.windows(digits.len()).any(|at| at == digits))
}

// Verifies: PLT-088.
// Example: PLT-088/a.
#[test]
fn nothing_that_leaves_the_gateway_holds_a_digit_of_the_pin() {
    let mut gateway = Gateway::new(english());
    let mut vault = gateway.vault();
    let start = gateway.dialled("s1", NUMBER);
    vault.start(&start, "s1", NUMBER).unwrap();
    let step = step(&payment(TO), &gateway.words);
    gateway.secret("s1", &step).unwrap();
    let sealed = gateway.digits("s1", b"4821".to_vec()).unwrap();
    assert!(!holds(&gateway.out, b"4821"));
    let opened = vault.open(&sealed, "s1", &step.content, &step.wanted);
    assert_eq!(opened.unwrap(), b"4821");
    // The answer of the phone arrives a second time: no second envelope.
    assert!(matches!(
        gateway.digits("s1", b"4821".to_vec()),
        Err(Stopped::NoSecretPage)
    ));
}

// Verifies: PLT-040, PLT-041. The number and the session are those of the operator.
#[test]
fn a_line_cannot_claim_another_number_or_session() {
    let mut gateway = Gateway::new(english());
    let mut vault = gateway.vault();
    let start = gateway.dialled("s1", NUMBER);
    assert_eq!(
        vault.start(&start, "s1", "+251911999999"),
        Err(Refused::Statement)
    );
    let again = gateway.dialled("s1", NUMBER);
    assert_eq!(vault.start(&again, "s2", NUMBER), Err(Refused::Statement));
    // A statement counts once.
    let third = gateway.dialled("s1", NUMBER);
    assert_eq!(vault.start(&third, "s1", NUMBER), Ok(()));
    assert_eq!(vault.start(&third, "s1", NUMBER), Err(Refused::Statement));
    // A forger without the key of the line.
    let forged = Gateway::new(english()).dialled("s1", NUMBER);
    assert_eq!(vault.start(&forged, "s1", NUMBER), Err(Refused::Statement));
    // The session of the cell ends with that of the operator.
    gateway.hung_up("s1");
    let step = step(&payment(TO), &gateway.words);
    assert_eq!(gateway.secret("s1", &step), Err(Stopped::NoSession));
    assert!(matches!(
        gateway.digits("s1", b"4821".to_vec()),
        Err(Stopped::NoSession)
    ));
}

// Verifies: PLT-088. An envelope opens for one session, content and text only.
#[test]
fn an_envelope_of_one_page_opens_nothing_else() {
    let mut gateway = Gateway::new(english());
    let mut vault = gateway.vault();
    gateway.dialled("s1", NUMBER);
    let step_one = step(&payment(TO), &gateway.words);
    let other = step(&payment("+251911000002"), &gateway.words);
    gateway.secret("s1", &step_one).unwrap();
    let sealed = gateway.digits("s1", b"4821".to_vec()).unwrap();
    let tried = [
        (
            "s2",
            &step_one.content,
            &step_one.wanted,
            Refused::Statement,
        ),
        ("s1", &other.content, &step_one.wanted, Refused::Seal),
        ("s1", &step_one.content, &other.wanted, Refused::Seal),
    ];
    for (session, content, shown, why) in tried {
        let mut fresh = gateway.vault();
        assert_eq!(fresh.open(&sealed, session, content, shown), Err(why));
    }
    assert!(
        vault
            .open(&sealed, "s1", &step_one.content, &step_one.wanted)
            .is_ok()
    );
}

// Verifies: PLT-087.
// Example: PLT-087/a.
#[test]
fn a_page_that_differs_by_one_character_is_not_sent() {
    let honest = step(&payment(TO), &english());
    let lies = [
        SecretStep {
            wanted: honest.wanted.replace("500.00", "5.00"),
            ..honest.clone()
        },
        SecretStep {
            wanted: "Enter PIN to see your balance".to_owned(),
            ..honest.clone()
        },
        SecretStep {
            wanted: format!("{} ", honest.wanted),
            ..honest.clone()
        },
        SecretStep {
            release: "release-2",
            ..honest.clone()
        },
        SecretStep {
            content: b"{}".to_vec(),
            ..honest.clone()
        },
    ];
    for lie in lies {
        let mut gateway = Gateway::new(english());
        gateway.dialled("s1", NUMBER);
        assert!(gateway.secret("s1", &lie).is_err());
        assert!(gateway.out.is_empty() && !gateway.is_open("s1"));
        assert_eq!(gateway.signals, ["page"]);
    }
}

// Verifies: PLT-087.
// Example: PLT-087/b.
#[test]
fn an_ordinary_page_with_a_word_for_a_pin_is_not_sent() {
    let words = amharic();
    for page in [
        "Enter your PIN",
        "Enter your P.I.N",
        "Enter your p i n",
        "PINcode:",
        "yourPIN",
        "ፒንዎን ያስገቡ",
        "Enter P\u{200b}IN",
        "Enter P\u{202e}NI",
    ] {
        assert!(asks_for_pin(page, &words), "{page:?}");
    }
    assert!(!asks_for_pin("1 Send 2 Pay\n3 Shipping", &words));
    let mut silent = words;
    silent.pin_words.clear();
    assert!(
        asks_for_pin("1 Send", &silent),
        "nothing is known without the words"
    );
    let mut gateway = Gateway::new(english());
    gateway.dialled("s1", NUMBER);
    let refused = gateway.ordinary("s1", "Enter your PIN");
    assert_eq!(refused, Err(Stopped::PinWordOnOrdinaryPage));
    assert!(gateway.out.is_empty() && !gateway.is_open("s1"));
}

// Verifies: RCH-051. Every alphabet has its own length.
#[test]
fn pages_are_measured_in_their_alphabet() {
    assert!(fits(&"a".repeat(182)) && !fits(&"a".repeat(183)));
    assert!(fits(&"ሀ".repeat(70)) && !fits(&"ሀ".repeat(71)));
    assert_eq!(units("€[", Alphabet::Gsm7), 4);
    assert!(fits(&"€".repeat(91)) && !fits(&"€".repeat(92)));
    // One character outside GSM-7 sends the whole text in UCS-2; two units for one of these.
    assert_eq!(alphabet("abc ✓"), Alphabet::Ucs2);
    assert!(!fits(&format!("{}✓", "a".repeat(70))));
    assert!(!fits(&"😀".repeat(36)));
}

// Verifies: PRF-018.
// Example: PRF-018/a.
#[test]
fn a_long_page_is_divided_between_two_rows_and_is_always_the_same() {
    let content = ussd_content(&payment(TO));
    let one = secret_page(&content, &english()).unwrap();
    assert_eq!(
        one.pages(),
        ["Send 500.00 ETB to +251911223344 Al* Be*. Fee 5.00 ETB. Total 505.00 ETB. Enter PIN"]
    );
    let two = secret_page(&content, &amharic()).unwrap();
    assert_eq!(two, secret_page(&content, &amharic()).unwrap());
    let [first, second] = two.pages() else {
        panic!("two pages");
    };
    assert_eq!(first, "ላክ 500.00 ETB ወደ +251911223344 Al* Be*. 1 Next");
    assert_eq!(second, "የአገልግሎት ክፍያ መጠን 5.00 ETB ድምር 505.00 ETB ፒን ያስገቡ");
    assert!(first.encode_utf16().count() <= 70 && second.encode_utf16().count() <= 70);
    assert_eq!(content.act().write(), "payment_send");
}

// Verifies: PRF-018, RCH-051. What does not fit on two pages cannot be confirmed; a missing
// word or a second place for the value refuses the page.
#[test]
fn a_page_is_refused_rather_than_cut() {
    let content = ussd_content(&payment(TO));
    let mut long = english();
    long.labels
        .insert("total".to_owned(), format!("{} {{v}}", "x".repeat(200)));
    assert!(secret_page(&content, &long).is_err());
    for label in ["Fee", "{v} {v}", "Fee\n{v}"] {
        let mut words = english();
        words.labels.insert("charges".to_owned(), label.to_owned());
        assert!(secret_page(&content, &words).is_err(), "{label:?}");
    }
    let mut words = english();
    words.labels.remove("amount");
    assert!(secret_page(&content, &words).is_err());
}
