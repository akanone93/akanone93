// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The PIN and what may be seen without it.

use reach::ussd::{
    AfterWrongPin, BeforePin, Dialled, OutcomeWords, PageKind, PinFor, PinReport, PrivatePages,
    after_wrong_pin, dialled, fill_before_pin, not_enabled_page, pin_needed, result_page,
};

use crate::gateway::{Gateway, Refused};
use crate::road::{NUMBER, Phone, TO, person};
use crate::tree::pages;
use crate::words::{english, payment, step};

pub(crate) fn outcome_words() -> OutcomeWords {
    OutcomeWords {
        wrong: "Not right. {v} tries left".to_owned(),
        recover: "Locked. Go to an agent with your identity card".to_owned(),
        unknown: "The result follows by SMS".to_owned(),
        done: "Sent. Ref {v}".to_owned(),
        not_enabled: "Switch USSD on in the app or at an agent".to_owned(),
    }
}

// Verifies: RCH-060.
// Example: RCH-060/a.
// Example: RCH-060/b.
#[test]
fn a_direct_code_only_fills_the_confirmation_and_a_wrong_one_does_nothing() {
    let receiver = "0911234567".to_owned();
    assert_eq!(
        dialled("*123*1*0911234567*500#", "123"),
        Dialled::Confirm {
            receiver,
            amount: 500
        }
    );
    assert_eq!(dialled("*123#", "123"), Dialled::Menu);
    for code in [
        "*123*1*0911234567*500*4821#",
        "*123*1*0911234567*4821*500#",
        "*123*4821#",
        "*123*2*0911234567*500#",
        "*123*1*0911234567*0500#",
        "*123*1*0911234567*5.00#",
        "*123*1*0911234567*-5#",
        "*123*1*0911234567*1000000000000#",
        "*123*1*12*500#",
        "*123*1*0911234567#",
        "*999*1*0911234567*500#",
        "*123*1*0911234567*500",
        "123*1*0911234567*500#",
        "*123*1**500#",
        "",
    ] {
        assert_eq!(dialled(code, "123"), Dialled::MenuWithNote, "{code}");
    }
    let printed = format!("{:?}", dialled("*123*1*0911234567*500#", "123"));
    assert_eq!(printed, "Confirm");
}

// Verifies: RCH-060. What a code fills still needs the PIN; until then nothing moves.
#[test]
fn a_direct_code_moves_nothing_before_the_pin() {
    let Dialled::Confirm { receiver, amount } = dialled("*123*1*0911234567*500#", "123") else {
        panic!("the confirmation page");
    };
    let mut phone = Phone::new();
    phone.dial("s1");
    phone.input("s1", 0, &receiver);
    phone.input("s1", 1, &format!("{amount}.00"));
    assert_eq!(
        (phone.cell.quotes.len(), phone.cell.movements.len()),
        (1, 0)
    );
    let needed = pin_needed(PageKind::Confirmation, &PrivatePages::default(), "s1");
    assert_eq!(needed, Some(PinFor::Approval));
}

// Verifies: RCH-061.
#[test]
fn before_the_pin_only_masked_names_destinations_and_card_digits_stand() {
    let name = BeforePin::masked_name("Al* Be*").unwrap();
    let number = BeforePin::destination(TO).unwrap();
    let card = BeforePin::card_last_four("4242").unwrap();
    let page = fill_before_pin(
        "{n} {p} {c}?",
        &[("n", &name), ("p", &number), ("c", &card)],
    );
    assert_eq!(page.unwrap(), format!("Al* Be* {TO} 4242?"));
    for full in ["Alemu Bekele", "Alemu* B*", "Al* Bekele", "A*\nB*", "", "*"] {
        assert!(BeforePin::masked_name(full).is_none(), "{full:?}");
    }
    for other in ["500.00 ETB", "12", "Alemu", "12345\n6"] {
        assert!(BeforePin::destination(other).is_none(), "{other:?}");
    }
    for long in ["4242424242424242", "42", "4 24"] {
        assert!(BeforePin::card_last_four(long).is_none(), "{long:?}");
    }
    assert!(fill_before_pin("{balance}", &[]).is_err());
}

// Verifies: RCH-061. The PIN of a private page opens one session and approves nothing.
#[test]
fn the_pin_of_a_private_page_opens_that_session_and_approves_nothing() {
    let mut private = PrivatePages::default();
    assert_eq!(
        pin_needed(PageKind::Private, &private, "s1"),
        Some(PinFor::View)
    );
    private.opened("s1");
    assert_eq!(pin_needed(PageKind::Private, &private, "s1"), None);
    assert_eq!(
        pin_needed(PageKind::Private, &private, "s2"),
        Some(PinFor::View)
    );
    assert_eq!(
        pin_needed(PageKind::Confirmation, &private, "s1"),
        Some(PinFor::Approval)
    );
    assert_eq!(pin_needed(PageKind::Open, &private, "s2"), None);
}

// Verifies: RCH-059, RCH-061, PRF-018. Over every page of §15.
#[test]
fn every_page_that_asks_for_a_pin_has_a_content() {
    let pages = pages();
    let by_pin: Vec<_> = pages.iter().filter(|p| p.input == "PIN").collect();
    assert!(by_pin.len() > 10);
    for page in by_pin {
        assert!(page.secret, "{}", page.path);
    }
    for page in pages.iter().filter(|p| p.text.contains("Enter PIN")) {
        assert!(page.secret, "{}", page.path);
    }
    let view = pages.iter().find(|p| p.path == "P").unwrap();
    assert!(view.secret && view.operations == ["identity.VerifyUssdPin"]);
    // What ends a payment is confirmed, also behind a private page.
    for page in pages
        .iter()
        .filter(|p| p.path.rsplit('.').next() == Some("C"))
    {
        assert!(page.secret, "{}", page.path);
    }
}

// Verifies: PRF-018, RCH-061. What was typed for a view confirms no payment.
#[test]
fn the_envelope_of_one_page_confirms_no_payment() {
    let mut gateway = Gateway::new(english());
    let mut vault = gateway.vault();
    gateway.dialled("s1", NUMBER);
    let shown = step(&payment(TO), &gateway.words);
    let other = step(&payment("+251911000009"), &gateway.words);
    gateway.secret("s1", &other).unwrap();
    let sealed = gateway.digits("s1", b"4821".to_vec()).unwrap();
    let opened = vault.open(&sealed, "s1", &shown.content, &shown.wanted);
    assert_eq!(opened, Err(Refused::Seal));
}

// Verifies: RCH-062.
// Example: RCH-062/a.
#[test]
fn the_third_wrong_pin_ends_with_the_way_to_recover() {
    let (words, pin) = (outcome_words(), english());
    let page = |report| after_wrong_pin(report, &words, &pin).unwrap();
    for left in [2, 1] {
        let report = PinReport::Wrong {
            attempts_left: left,
        };
        let shown = format!("Not right. {left} tries left");
        assert!(page(Some(report)) == AfterWrongPin::AskAgain(shown));
    }
    let recover = AfterWrongPin::End(words.recover.clone());
    assert!(page(Some(PinReport::Locked)) == recover);
    assert!(page(Some(PinReport::Wrong { attempts_left: 0 })) == recover);
    assert!(page(None) == AfterWrongPin::End(words.unknown.clone()));
    // A page without a content never names the PIN.
    let mut naming = words.clone();
    naming.recover = "PIN locked".to_owned();
    assert!(after_wrong_pin(Some(PinReport::Locked), &naming, &pin).is_err());
}

// Verifies: RCH-059, RCH-064.
#[test]
fn a_result_carries_its_reference_and_a_refusal_the_way_to_opt_in() {
    let (words, pin) = (outcome_words(), english());
    assert_eq!(result_page("MV1", &words, &pin).unwrap(), "Sent. Ref MV1");
    assert!(result_page("", &words, &pin).is_err());
    assert!(result_page("MV1\n2 Pay", &words, &pin).is_err());
    let mut bare = words.clone();
    bare.done = "Sent.".to_owned();
    assert!(result_page("MV1", &bare, &pin).is_err());
    assert_eq!(not_enabled_page(&words, &pin).unwrap(), words.not_enabled);
}

// Verifies: RCH-063, PLT-088.
#[test]
fn the_pin_stands_nowhere_after_a_payment_and_a_break() {
    let mut phone = Phone::new();
    phone.dial("s1");
    phone.input("s1", 0, TO);
    let sealed = phone.confirm("s1");
    let answer = format!("{:?}", phone.approve("s1"));
    phone.store.interrupt(NUMBER);
    let resumed = format!("{:?}", phone.comes_back(person(1), false));
    let mut all: Vec<Vec<u8>> = phone.gateway.out.clone();
    all.extend([phone.store.raw(), sealed.envelope, sealed.statement.into()]);
    all.extend(phone.cell.sms.iter().map(|sms| sms.clone().into_bytes()));
    all.extend([answer.into_bytes(), resumed.into_bytes()]);
    let state = phone.store.load(NUMBER).unwrap();
    all.push(format!("{state:?}").into_bytes());
    for one in all {
        assert!(!one.windows(4).any(|at| at == b"4821"));
    }
}
