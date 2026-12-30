// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Samples of contents that a person confirms.

use proofs::{
    Account, Act, Binding, CardOnline, Channel, CodePurpose, ConfirmedFor, Entry, Exchange, Hash,
    LoanAccept, Mandate, Money, MovementType, Payee, PayeeName, PayerCode, Payment, PaymentFile,
    PayoutNow, PhoneAdd, Rate, Step,
};

use super::values::{DEVANAGARI, TAMIL, YORUBA};
use super::w;

pub const UNTIL: &str = "2026-12-22T09:20:04.120Z";
pub const QUOTE: &str = "qte_01jv0000000000000000000000";
pub const APPROVAL: &str = "apr_01jv0000000000000000000000";
pub const SESSION: &str = "ses_01jv0000000000000000000000";
pub const CUSTOMER: &str = "pty_01jv000000000000000000000c";

pub fn binding(reference: &str) -> Binding {
    Binding {
        reference: w(reference),
        until: w(UNTIL),
    }
}

pub fn money(minor_units: u64, currency: &str) -> Money {
    Money::new(minor_units, w(currency)).unwrap()
}

pub fn payee(to: &str, label: Option<&str>) -> Payee {
    Payee::new(w(to), label.map(w)).unwrap()
}

/// ETB 500.00 to a phone number, with a fee of ETB 5.00.
pub fn payment() -> Payment {
    Payment {
        movement: MovementType::P2pTransfer,
        step: Step::Order,
        amount: money(50_000, "ETB"),
        payee: payee("phone:+251911223344", None),
        name: PayeeName::Confirmed(w("Abebe Bikila")),
        charges: money(500, "ETB"),
        exchange: None,
        date: None,
        from: None,
    }
}

/// A destination in its machine form, the word of the register beside it, a type of movement
/// that goes there, and what a person sees.
pub const DESTINATIONS: &[(&str, &str, &str, &str, &str)] = &[
    (
        "phone:+251911223344",
        "",
        "p2p_transfer",
        "phone",
        "+251911223344",
    ),
    (
        "number:471930582684",
        "",
        "own_transfer",
        "account",
        "471930582684",
    ),
    (
        "held:lon_01jv00000000000000004t2x9p",
        "",
        "loan_repayment",
        "account",
        "4T2X9P",
    ),
    (
        "held:sav_01jv00000000000000004t2x9p",
        "",
        "savings_contribution",
        "account",
        "4T2X9P",
    ),
    (
        "held:grp_01jv00000000000000004t2x9p",
        "",
        "group_contribution",
        "account",
        "4T2X9P",
    ),
    ("origin:K7QM4T2X9PW", "", "refund", "account", "K7QM4T2X9PW"),
    (
        "bank:CBETETAA:1000123456789",
        "",
        "bank_transfer_out",
        "account",
        "CBETETAA 1000123456789",
    ),
    (
        "wallet:PROVIDER1:+2348012345678",
        "",
        "remit_out",
        "account",
        "PROVIDER1 +2348012345678",
    ),
    (
        "biller:bil_01jv0000000000000000000000:7700123",
        "WATER",
        "bill_payment",
        "account",
        "WATER 7700123",
    ),
    (
        "merchant:mer_01jv0000000000000000000000:til_01jv0000000000000000000000",
        "204417",
        "merchant_payment",
        "account",
        "204417",
    ),
    (
        "agent:agt_01jv0000000000000000000000",
        "104233",
        "cash_out",
        "account",
        "104233",
    ),
    (
        "card:TOKEN9",
        "4821",
        "instant_out",
        "account",
        "\u{2022}\u{2022}\u{2022}\u{2022} 4821",
    ),
    (
        "partner:ptn_01jv0000000000000000000000:POLICY77",
        "INSURE",
        "partner_payment",
        "account",
        "INSURE POLICY77",
    ),
];

/// Movements of the other acts, with a destination for each.
const MORE_MOVEMENTS: &[(&str, &str)] = &[
    ("airtime_purchase", "phone:+251911223344"),
    ("float_topup", "number:471930582684"),
    ("cash_in", "number:471930582684"),
    ("float_transfer", "number:471930582684"),
    ("float_withdrawal", "number:471930582684"),
    ("loan_cancellation", "held:lon_01jv00000000000000004t2x9p"),
    ("savings_withdrawal", "number:471930582684"),
    ("points_redeem", "number:471930582684"),
];

/// Gets one sample of every act.
pub trait ActVisitor {
    fn visit<A: Act + Clone>(&mut self, name: &str, facts: &A, reference: &str, channel: Channel);
}

pub fn every_act(visitor: &mut impl ActVisitor) {
    for channel in [Channel::App, Channel::Ussd] {
        for (to, label, movement, _, _) in DESTINATIONS {
            let facts = Payment {
                movement: w(movement),
                payee: payee(to, (!label.is_empty()).then_some(label)),
                name: PayeeName::Differs(w("Corner shop of the old market")),
                ..payment()
            };
            visitor.visit(&format!("{movement} to {to}"), &facts, QUOTE, channel);
        }
        every_payment(visitor, channel);
        let loan = LoanAccept {
            amount: money(50_000, "ETB"),
            total: money(55_000, "ETB"),
            last_day: w("2027-01-31"),
            contract: Hash::of(b"contract"),
        };
        visitor.visit("contract of a loan", &loan, APPROVAL, channel);
        let code = PayerCode {
            purpose: CodePurpose::CashOut,
            most: money(50_000, "ETB"),
            only: Some(payee(
                "agent:agt_01jv0000000000000000000000",
                Some("104233"),
            )),
        };
        visitor.visit("payer code for one outlet", &code, APPROVAL, channel);
        for (name, purpose, most) in [
            (
                "payer code for a shop",
                CodePurpose::MerchantPayment,
                50_000,
            ),
            ("payer code without money", CodePurpose::BalancePrint, 0),
            ("payer code for a card", CodePurpose::CardHandout, 0),
        ] {
            let code = PayerCode {
                purpose,
                most: money(most, "ETB"),
                only: None,
            };
            visitor.visit(name, &code, APPROVAL, channel);
        }
        let envelope = Hash::of(b"envelope");
        for (name, entry) in [
            ("new PIN", Entry::PinNew),
            ("new PIN again", Entry::PinAgain(envelope)),
            ("present PIN", Entry::PinPresent(envelope)),
        ] {
            visitor.visit(name, &entry, SESSION, channel);
        }
    }
    visitor.visit("private pages", &Entry::View, SESSION, Channel::Ussd);
    visitor.visit("sign-in", &Entry::SignIn, SESSION, Channel::App);
    only_in_the_app(visitor);
}

fn every_payment(visitor: &mut impl ActVisitor, channel: Channel) {
    visitor.visit("payment with charges", &payment(), QUOTE, channel);
    for (movement, to) in MORE_MOVEMENTS {
        let facts = Payment {
            movement: w(movement),
            payee: payee(to, None),
            ..payment()
        };
        visitor.visit(movement, &facts, QUOTE, channel);
    }
    let free = Payment {
        charges: money(0, "ETB"),
        ..payment()
    };
    visitor.visit("payment without charges", &free, QUOTE, channel);
    let unnamed = Payment {
        movement: MovementType::ClaimTransfer,
        name: PayeeName::NotChecked(None),
        ..payment()
    };
    visitor.visit("payment without a name", &unnamed, QUOTE, channel);
    let claim = Payment {
        step: Step::Claim,
        ..unnamed
    };
    visitor.visit("claim", &claim, QUOTE, channel);
    let hand_over = Payment {
        movement: MovementType::CashOut,
        step: Step::HandOver,
        ..payment()
    };
    let hand_over = ConfirmedFor {
        facts: hand_over,
        party: w(CUSTOMER),
    };
    visitor.visit("cash handed over", &hand_over, QUOTE, channel);
    let full = Payment {
        movement: MovementType::RemitOut,
        name: PayeeName::NotChecked(Some(w("Zo\u{eb} \u{12a0}\u{1260}\u{1260}"))),
        exchange: Some(Exchange {
            received: money(873, "USD"),
            rate: w::<Rate>("1 USD = 57.25 ETB"),
        }),
        date: Some(w("2026-12-24")),
        from: Some(w("Corner shop")),
        ..payment()
    };
    visitor.visit("payment with every row", &full, QUOTE, channel);
    for (language, name) in [("Yoruba", YORUBA), ("Hindi", DEVANAGARI), ("Tamil", TAMIL)] {
        let named = Payment {
            name: PayeeName::Differs(w(name)),
            ..payment()
        };
        let line = format!("payment to a name in {language}");
        visitor.visit(&line, &named, QUOTE, channel);
    }
}

/// ETB 500.00 of an open batch to an account at a bank, for ETB 5.00.
pub fn payout() -> PayoutNow {
    PayoutNow {
        amount: money(50_000, "ETB"),
        charges: money(500, "ETB"),
        payee: payee("bank:CBETETAA:1000123456789", None),
        day: w("2026-12-23"),
    }
}

fn only_in_the_app(visitor: &mut impl ActVisitor) {
    let file = PaymentFile {
        count: 12,
        total: money(125_000_000, "ETB"),
        file: w("salaries-12.csv"),
        root: Hash::of(b"items"),
    };
    let container = "blk_01jv0000000000000000000000";
    visitor.visit("file of payments", &file, container, Channel::App);
    let mandate = Mandate {
        payee: payee("number:471930582684", None),
        name: w("Abebe Bikila"),
        most: money(50_000, "ETB"),
        schedule: w("monthly;12;2027-12-31"),
    };
    let mandate_id = "mnd_01jv0000000000000000000000";
    visitor.visit("mandate", &mandate, mandate_id, Channel::App);
    let card = CardOnline {
        card: Account::card(&w("4821")).unwrap(),
        amount: money(1_999, "USD"),
        shop: w("SHOP.EXAMPLE"),
        country: w("nl"),
        total: Some(money(114_443, "ETB")),
    };
    visitor.visit("online card payment", &card, APPROVAL, Channel::App);
    visitor.visit("payout at once", &payout(), APPROVAL, Channel::App);
    let phone = PhoneAdd {
        model: w("Model 7"),
        phone_key: Hash::of(b"phone key"),
        approval_key: Some(Hash::of(b"approval key")),
        first_envelope: Some(Hash::of(b"envelope")),
    };
    let registration = "app_01jv0000000000000000000000";
    visitor.visit("enrolment of a phone", &phone, registration, Channel::App);
}
