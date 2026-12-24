// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The content of a confirmation: what the maker writes and what the reader refuses.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{
    Act, ActCode, Channel, ConfirmedFor, Content, Entry, Exchange, Hash, LoanAccept, Money,
    MovementType, Payee, PayeeName, PayerCode, Payment, PhoneAdd, Refusal, RowKey, RowValue, Step,
    Word, content,
};
use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use support::confirm::{
    APPROVAL, ActVisitor, CUSTOMER, DESTINATIONS, QUOTE, SESSION, UNTIL, binding, every_act, money,
    payee, payment,
};
use support::w;

fn made<A: Act>(facts: &A, reference: &str, channel: Channel) -> Result<String, Refusal> {
    content(facts, &binding(reference), channel)?.write()
}

/// Key and value of every row.
fn rows(facts: &impl Act, channel: Channel) -> Vec<(String, String)> {
    let content = content(facts, &binding(QUOTE), channel).unwrap();
    let rows = content.rows().iter();
    rows.map(|row| (row.key().write(), row.value().write()))
        .collect()
}

fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    let pair = |(key, value): &(&str, &str)| ((*key).to_owned(), (*value).to_owned());
    rows.iter().map(pair).collect()
}

// Verifies: PRF-006, PRF-019.
// Example: PRF-006/a.
#[test]
fn a_payment_is_written_in_codes_and_values() {
    let text = made(&payment(), QUOTE, Channel::App).unwrap();
    let row = |key, kind, value| format!(r#"{{"key":"{key}","type":"{kind}","value":"{value}"}}"#);
    let rows = [
        row("amount", "amount", "500.00 ETB"),
        row("to_account", "phone", "+251911223344"),
        row("to_name", "name", "Abebe Bikila"),
        row("name_check", "code", "confirmed"),
        row("charges", "amount", "5.00 ETB"),
        row("total", "amount", "505.00 ETB"),
    ];
    let rows = rows.join(",");
    let whole = format!(
        r#"{{"act":"payment_send","ref":"{QUOTE}","rows":[{rows}],"until":"{UNTIL}","v":"1"}}"#
    );
    assert_eq!(text, whole);
}

struct ReadBack(Vec<ActCode>);

impl ActVisitor for ReadBack {
    fn visit<A: Act + Clone>(&mut self, name: &str, facts: &A, reference: &str, channel: Channel) {
        let made = content(facts, &binding(reference), channel)
            .unwrap_or_else(|refusal| panic!("{name}: {refusal}"));
        let text = made.write().unwrap();
        let read = Content::read(text.as_bytes()).unwrap_or_else(|_| panic!("{name}"));
        assert!(read == made && read.write().unwrap() == text, "{name}");
        assert_eq!(made.compare(text.as_bytes()), Ok(()), "{name}");
        self.0.push(made.act());
    }
}

// Verifies: PRF-003, PRF-006, PRF-019.
#[test]
fn the_reader_accepts_what_the_maker_writes_for_every_act() {
    let mut seen = ReadBack(Vec::new());
    every_act(&mut seen);
    for act in [
        "payment_send",
        "payment_own",
        "payment_shop",
        "payment_bill",
        "payment_partner",
        "payment_claim",
        "payment_refund",
        "cash_out",
        "cash_hand_over",
        "loan_repay",
        "savings_put_in",
        "payment_file",
        "mandate",
        "loan_accept",
        "payer_code",
        "card_online",
        "phone_add",
        "sign_in",
        "view",
        "pin_new",
        "pin_again",
        "pin_present",
    ] {
        assert!(seen.0.contains(&w(act)), "{act}");
    }
}

// Verifies: PRF-019.
#[test]
fn every_destination_has_its_one_text() {
    for (to, label, _, kind, value) in DESTINATIONS {
        let facts = Payment {
            movement: if to.starts_with("origin") {
                MovementType::Refund
            } else {
                MovementType::P2pTransfer
            },
            payee: payee(to, (!label.is_empty()).then_some(label)),
            ..payment()
        };
        let content = content(&facts, &binding(QUOTE), Channel::App).unwrap();
        let shown = content.row(RowKey::ToAccount).unwrap();
        assert_eq!(
            (shown.kind().write(), shown.write()),
            ((*kind).into(), (*value).into())
        );
        assert_eq!(facts.payee.to().write(), *to);
        let other = if label.is_empty() {
            Some(w("77"))
        } else {
            None
        };
        assert!(Payee::new(w(to), other).is_err(), "{to}");
    }
}

// Verifies: PRF-019.
#[test]
fn an_endpoint_without_a_form_is_refused() {
    for text in [
        "",
        "phone",
        "phone:",
        "phone:251911223344",
        "phone:+0911223344",
        "phone:+25191122334455667",
        "phone:+251 911223344",
        "number:47-19",
        "number:47A",
        "number:",
        "held:mov_01jv0000000000000000000000",
        "held:lon_1",
        "origin:K7QM-4T2X-9PC",
        "origin:k7qm4t2x9pc",
        "origin:K7QM4T2X9P",
        "bank:CBETETAA",
        "bank:CBETETAA:1000 123",
        "bank:CBETETAA:1:2",
        "bank:cbetetaa:1",
        "wallet:P:2348012345678",
        "biller:WATER:7",
        "biller:bil_01jv0000000000000000000000:12-3",
        "merchant:mer_01jv0000000000000000000000",
        "agent:104233",
        "card:",
        "system:1000",
        "outlet:7",
        "Phone:+251911223344",
    ] {
        assert!(proofs::Destination::read(text).is_err(), "{text}");
    }
}

// Verifies: PRF-006, PRF-019. The act follows from the type of the movement alone.
// Example: PRF-006/c.
#[test]
fn the_act_follows_from_the_movement() {
    let act = |movement: &str, step| w::<MovementType>(movement).act(step).map(|act| act.write());
    for (movement, expected) in [
        ("p2p_transfer", "payment_send"),
        ("remit_out", "payment_send"),
        ("fx_conversion", "payment_own"),
        ("prepaid_purchase", "payment_bill"),
        ("airtime_purchase", "payment_airtime"),
        ("float_topup", "payment_in"),
        ("cash_in", "cash_in"),
        ("float_transfer", "float_send"),
        ("float_withdrawal", "float_withdraw"),
        ("loan_recovery", "loan_repay"),
        ("loan_cancellation", "loan_cancel"),
        ("deposit_open", "savings_put_in"),
        ("group_payout", "savings_take_out"),
        ("points_redeem", "points_redeem"),
        ("bulk_payment", "payment_file"),
        ("loan_disbursement", "loan_accept"),
        ("online_approval", "card_online"),
    ] {
        assert_eq!(
            act(movement, Step::Order).as_deref(),
            Some(expected),
            "{movement}"
        );
    }
    assert_eq!(
        act("claim_transfer", Step::Claim).as_deref(),
        Some("payment_claim")
    );
    assert_eq!(
        act("cash_out", Step::HandOver).as_deref(),
        Some("cash_hand_over")
    );
    for (movement, step) in [
        ("p2p_transfer", Step::Claim),
        ("cash_in", Step::HandOver),
        ("claim_transfer", Step::HandOver),
        ("reversal", Step::Order),
        ("network_debit", Step::Order),
        ("debit_collect", Step::Order),
        ("currency_replacement", Step::Order),
        ("fee", Step::Order),
        ("settlement_payout", Step::Order),
    ] {
        assert_eq!(act(movement, step), None, "{movement}");
    }
    let shown = made(&payment(), QUOTE, Channel::App).unwrap();
    let asked = shown.replace("payment_send", "payment_in");
    let own = content(&payment(), &binding(QUOTE), Channel::App).unwrap();
    assert_eq!(own.compare(asked.as_bytes()), Err(Refusal::Differs));
}

// Verifies: PRF-006.
// Example: PRF-006/b.
#[test]
fn another_number_than_the_confirmed_one_differs() {
    let confirmed = made(&payment(), QUOTE, Channel::App).unwrap();
    let ordered = Payment {
        payee: payee("phone:+251911223345", None),
        ..payment()
    };
    let own = content(&ordered, &binding(QUOTE), Channel::App).unwrap();
    assert_eq!(own.compare(confirmed.as_bytes()), Err(Refusal::Differs));
    assert_eq!(own.compare(b"{}"), Err(Refusal::Form));
    let other = content(
        &payment(),
        &binding("qte_01jv0000000000000000000001"),
        Channel::App,
    );
    assert_eq!(
        other.unwrap().compare(confirmed.as_bytes()),
        Err(Refusal::Differs)
    );
}

// Verifies: PRF-018.
// Example: PRF-018/b.
#[test]
fn on_ussd_the_name_is_masked_and_the_number_is_complete() {
    let expected = [
        ("amount", "500.00 ETB"),
        ("to_account", "+251911223344"),
        ("to_name", "Ab\u{2022} Bi\u{2022}"),
        ("charges", "5.00 ETB"),
        ("total", "505.00 ETB"),
    ];
    assert_eq!(rows(&payment(), Channel::Ussd), pairs(&expected));
    let confirmed = made(&payment(), QUOTE, Channel::Ussd).unwrap();
    let same_mask = Payment {
        payee: payee("phone:+251911223399", None),
        name: PayeeName::Confirmed(w("Abel Birhanu")),
        ..payment()
    };
    let own = content(&same_mask, &binding(QUOTE), Channel::Ussd).unwrap();
    assert!(own.row(RowKey::ToName) == Some(&RowValue::Name(w("Ab\u{2022} Bi\u{2022}"))));
    assert_eq!(own.compare(confirmed.as_bytes()), Err(Refusal::Differs));
    let free = Payment {
        charges: money(0, "ETB"),
        name: PayeeName::NotChecked(Some(w("Twenty characters 20"))),
        movement: MovementType::MerchantPayment,
        payee: payee(
            "merchant:mer_01jv0000000000000000000000:til_01jv0000000000000000000000",
            Some("204417"),
        ),
        ..payment()
    };
    let name = |name: &str| Payment {
        name: PayeeName::NotChecked(Some(w(name))),
        ..free.clone()
    };
    let shop = |shown| {
        pairs(&[
            ("amount", "500.00 ETB"),
            ("to_account", "204417"),
            ("to_name", shown),
            ("name_check", "not_checked"),
        ])
    };
    assert_eq!(rows(&free, Channel::Ussd), shop("Twenty characters 20"));
    let longer = name("Twenty characters 201");
    assert_eq!(rows(&longer, Channel::Ussd), shop("Twenty characters 20*"));
}

// Verifies: PRF-018, PRF-019.
#[test]
fn an_act_is_refused_on_a_channel_that_cannot_show_it() {
    let phone = PhoneAdd {
        model: w("Model 7"),
        phone_key: Hash::of(b"key"),
        approval_key: None,
        first_envelope: None,
    };
    let refused = Some(Refusal::Channel);
    assert_eq!(made(&phone, SESSION, Channel::Ussd).err(), refused);
    assert_eq!(made(&Entry::SignIn, SESSION, Channel::Ussd).err(), refused);
    assert_eq!(made(&Entry::View, SESSION, Channel::App).err(), refused);
    let portal = made(&payment(), QUOTE, Channel::Business);
    assert_eq!(portal, made(&payment(), QUOTE, Channel::App));
}

fn refused(facts: &impl Act, reference: &str) {
    assert_eq!(
        made(facts, reference, Channel::App).err(),
        Some(Refusal::Content)
    );
}

// Verifies: PRF-006, PRF-019.
#[test]
fn facts_that_do_not_fit_each_other_make_no_content() {
    let exchange = |received: Money, rate: &str| {
        Some(Exchange {
            received,
            rate: w(rate),
        })
    };
    let wrong = [
        Payment {
            amount: money(0, "ETB"),
            ..payment()
        },
        Payment {
            charges: money(500, "USD"),
            ..payment()
        },
        Payment {
            amount: money(i64::MAX.unsigned_abs(), "ETB"),
            ..payment()
        },
        Payment {
            movement: MovementType::Reversal,
            ..payment()
        },
        Payment {
            movement: MovementType::BulkPayment,
            ..payment()
        },
        Payment {
            movement: MovementType::Refund,
            ..payment()
        },
        Payment {
            payee: payee("origin:K7QM4T2X9PW", None),
            ..payment()
        },
        Payment {
            movement: MovementType::FxConversion,
            ..payment()
        },
        Payment {
            step: Step::Claim,
            ..payment()
        },
        Payment {
            exchange: exchange(money(873, "USD"), "1 EUR = 60 ETB"),
            ..payment()
        },
        Payment {
            exchange: exchange(money(873, "ETB"), "1 USD = 57.25 ETB"),
            ..payment()
        },
        Payment {
            exchange: exchange(money(0, "USD"), "1 USD = 57.25 ETB"),
            ..payment()
        },
    ];
    for facts in &wrong {
        refused(facts, QUOTE);
    }
    for reference in [APPROVAL, SESSION, "mnd_01jv0000000000000000000000"] {
        refused(&payment(), reference);
    }
    let loan = LoanAccept {
        amount: money(50_000, "ETB"),
        total: money(49_999, "ETB"),
        last_day: w("2027-01-31"),
        contract: Hash::of(b"contract"),
    };
    refused(&loan, APPROVAL);
    for (purpose, most, only) in [
        ("cash_out", 0, None),
        ("balance_print", 1, None),
        ("cash_out", 1, Some(payee("phone:+251911223344", None))),
    ] {
        let most = money(most, "ETB");
        refused(
            &PayerCode {
                purpose: w(purpose),
                most,
                only,
            },
            APPROVAL,
        );
    }
    let same = Some(Hash::of(b"key"));
    let phone = PhoneAdd {
        model: w("Model 7"),
        phone_key: Hash::of(b"key"),
        approval_key: same,
        first_envelope: None,
    };
    refused(&phone, SESSION);
}

fn hand_over() -> Payment {
    Payment {
        movement: MovementType::CashOut,
        step: Step::HandOver,
        ..payment()
    }
}

// Verifies: PRF-006, PRF-019. What an agent confirms for a customer names the customer, so that
// it cannot serve another one. A sign-in names nobody else.
#[test]
fn a_hand_over_names_the_customer() {
    refused(&hand_over(), QUOTE);
    let for_party = |party: &str| ConfirmedFor {
        facts: hand_over(),
        party: w(party),
    };
    let other = "pty_01jv000000000000000000000d";
    let one = made(&for_party(CUSTOMER), QUOTE, Channel::App).unwrap();
    let two = made(&for_party(other), QUOTE, Channel::App).unwrap();
    assert_ne!(one, two);
    let read = Content::read(one.as_bytes()).unwrap();
    assert_eq!(read.for_party(), Some(&w(CUSTOMER)));
    let made_two = content(&for_party(other), &binding(QUOTE), Channel::App).unwrap();
    assert_eq!(made_two.compare(one.as_bytes()), Err(Refusal::Differs));
    let without = one.replace(&format!(r#""for":"{CUSTOMER}","#), "");
    assert_ne!(without, one);
    let read = Content::read(without.as_bytes());
    assert_eq!(read.err(), Some(Refusal::Content));
    let sign_in = ConfirmedFor {
        facts: Entry::SignIn,
        party: w(CUSTOMER),
    };
    refused(&sign_in, SESSION);
    let view = ConfirmedFor {
        facts: Entry::View,
        party: w(CUSTOMER),
    };
    let made = made(&view, SESSION, Channel::Ussd);
    assert_eq!(made.err(), Some(Refusal::Content));
}

// Verifies: PRF-019. At a registration `phone_add` names the first envelope of the new PIN, and
// only there.
#[test]
fn a_registration_names_the_first_envelope_and_a_further_phone_does_not() {
    let phone = |first_envelope| PhoneAdd {
        model: w("Model 7"),
        phone_key: Hash::of(b"key"),
        approval_key: None,
        first_envelope,
    };
    let envelope = Hash::of(b"envelope");
    let registration = "app_01jv0000000000000000000000";
    let text = made(&phone(Some(envelope)), registration, Channel::App).unwrap();
    let read = Content::read(text.as_bytes()).unwrap();
    assert_eq!(read.hash(), Some(envelope));
    refused(&phone(None), registration);
    for further in [SESSION, APPROVAL] {
        assert!(made(&phone(None), further, Channel::App).is_ok());
        refused(&phone(Some(envelope)), further);
        let moved = text.replace(registration, further);
        let read = Content::read(moved.as_bytes());
        assert_eq!(read.err(), Some(Refusal::Content), "{further}");
    }
}

// Verifies: PRF-019. Nothing of a person is printed.
#[test]
fn a_content_prints_nothing_of_a_person() {
    let content = content(&payment(), &binding(QUOTE), Channel::App).unwrap();
    assert_eq!(format!("{content:?}"), "Content(..)");
}

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(3), failure_persistence: None, ..ProptestConfig::default()
    })]

    // Verifies: PRF-003, PRF-006.
    #[test]
    fn the_same_facts_give_the_same_bytes_and_others_differ(
        amount in 1..1_000_000_000_u64, charges in 0..1_000_000_u64, digits in 1_000_000..9_999_999_u32,
        name in "[A-Za-z \u{1200}-\u{1248}\u{2019}]{0,40}[a-z]", ussd in any::<bool>(),
    ) {
        let channel = if ussd { Channel::Ussd } else { Channel::App };
        let facts = Payment {
            amount: money(amount, "KWD"),
            charges: money(charges, "KWD"),
            payee: payee(&format!("phone:+{digits}"), None),
            name: PayeeName::Differs(w(&name)),
            ..payment()
        };
        let text = made(&facts, QUOTE, channel).unwrap();
        let read = Content::read(text.as_bytes()).unwrap();
        prop_assert_eq!(read.write().unwrap(), text.clone());
        let other = Payment { amount: money(amount ^ 1 | 2, "KWD"), ..facts };
        let other = content(&other, &binding(QUOTE), channel).unwrap();
        prop_assert_eq!(other.compare(text.as_bytes()), Err(Refusal::Differs));
    }

    // Verifies: PRF-003, PRF-019. One changed byte is never the same content.
    #[test]
    fn a_changed_byte_never_passes(place in any::<prop::sample::Index>(), byte in any::<u8>()) {
        let content = content(&payment(), &binding(QUOTE), Channel::App).unwrap();
        let mut bytes = content.write().unwrap().into_bytes();
        let place = place.get_mut(&mut bytes);
        prop_assume!(*place != byte);
        *place = byte;
        prop_assert!(content.compare(&bytes).is_err());
        if let Ok(read) = Content::read(&bytes) {
            prop_assert_eq!(read.write().unwrap().into_bytes(), bytes);
        }
    }
}
