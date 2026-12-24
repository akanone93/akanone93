// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The payout at once of an open batch, as the owner confirms it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{ActCode, Channel, Content, PayoutNow, PinPurpose, Refusal, content};
use support::confirm::{APPROVAL, QUOTE, SESSION, binding, money, payee, payout};
use support::evidence::{Receiver, Sample, Way};
use support::w;

fn made(facts: &PayoutNow, reference: &str, channel: Channel) -> Result<String, Refusal> {
    content(facts, &binding(reference), channel)?.write()
}

// Verifies: PRF-006, PRF-019, STL-027.
#[test]
fn a_payout_shows_amount_charge_destination_and_arrival() {
    let text = made(&payout(), APPROVAL, Channel::App).unwrap();
    let rows = concat!(
        r#"{"key":"amount","type":"amount","value":"500.00 ETB"},"#,
        r#"{"key":"charges","type":"amount","value":"5.00 ETB"},"#,
        r#"{"key":"to_account","type":"account","value":"CBETETAA 1000123456789"},"#,
        r#"{"key":"day","type":"date","value":"2026-12-23"}"#,
    );
    assert_eq!(
        text,
        format!(
            r#"{{"act":"payout_now","ref":"{APPROVAL}","rows":[{rows}],"until":"2026-12-22T09:20:04.120Z","v":"1"}}"#
        )
    );
    let read = Content::read(text.as_bytes()).unwrap();
    assert_eq!(read.act(), ActCode::PayoutNow);
    assert_eq!(read.act().purpose(), PinPurpose::Approve);
    let free = PayoutNow {
        charges: money(0, "ETB"),
        ..payout()
    };
    let text = made(&free, APPROVAL, Channel::App).unwrap();
    assert!(text.contains(r#""value":"0.00 ETB""#));
}

// Verifies: PRF-018, STL-027.
#[test]
fn a_payout_is_not_confirmed_on_ussd() {
    let refusal = made(&payout(), APPROVAL, Channel::Ussd).err();
    assert_eq!(refusal, Some(Refusal::Channel));
    let portal = made(&payout(), APPROVAL, Channel::Business);
    assert_eq!(portal, made(&payout(), APPROVAL, Channel::App));
}

// Verifies: PRF-006, PRF-019, STL-027.
#[test]
fn a_payout_whose_facts_do_not_fit_makes_no_content() {
    let changes: [fn(&mut PayoutNow); 5] = [
        |payout| payout.amount = money(0, "ETB"),
        |payout| payout.charges = money(500, "USD"),
        |payout| payout.payee = payee("phone:+251911223344", None),
        |payout| payout.payee = payee("origin:K7QM4T2X9PW", None),
        |payout| payout.amount = money(500, "USD"),
    ];
    for change in changes {
        let mut facts = payout();
        change(&mut facts);
        let refusal = made(&facts, APPROVAL, Channel::App).err();
        assert_eq!(refusal, Some(Refusal::Content));
    }
    for reference in [QUOTE, SESSION, "blk_01jv0000000000000000000000"] {
        let refusal = made(&payout(), reference, Channel::App).err();
        assert_eq!(refusal, Some(Refusal::Content), "{reference}");
    }
}

// Verifies: PRF-005, PRF-006, STL-027. The confirmation counts for exactly this payout.
#[test]
fn a_changed_payout_is_another_one() {
    let receiver = Receiver::new();
    let binding = binding(APPROVAL);
    let sample = Sample::new(&payout(), &binding, Channel::App);
    let judged = |facts: PayoutNow| {
        let approved = sample.check(Way::Pin, facts, &binding, &receiver.known());
        approved.err()
    };
    assert_eq!(judged(payout()), None);
    let changes: [fn(&mut PayoutNow); 4] = [
        |payout| payout.amount = money(50_001, "ETB"),
        |payout| payout.charges = money(501, "ETB"),
        |payout| payout.payee = payee("bank:CBETETAA:1000123456780", None),
        |payout| payout.day = w("2026-12-24"),
    ];
    for change in changes {
        let mut facts = payout();
        change(&mut facts);
        assert_eq!(judged(facts), Some(Refusal::Differs));
    }
}
