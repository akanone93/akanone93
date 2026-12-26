// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An intruder in the cell, at the tap and at the database of the watch.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::format_collect,
    clippy::too_many_lines,
    missing_docs,
    reason = "a failed step stops the test; the test knows the shape of its data; small fixed numbers, and an overflow stops the test; the values are small and fixed; the test reads its surroundings and starts programs; the test starts programs and keeps its own state; short test texts are built; one case is told in one place; test programs have no public interface"
)]

mod console;
mod money;
mod parts;
mod reactions;
mod records;
mod report;
mod run;
mod second_look;
mod separation;
mod signals;
mod support;
mod verdicts;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use proofs::{
    Binding, Channel, Instant, Money, MovementType, Object, Payee, PayeeName, Payment,
    PhoneSignature, PinProof, PinPurpose, PinWay, Reference, RowKey, SignedBytes, Step, Value,
    Word as _, content,
};
use support::{TestKey, World, pin_stamp, seal, uuid, w};
use wallet_watch::Settings;

pub(crate) const PAYER: &str = "pty_01jv0000000000000000000001";
pub(crate) const PAYEE: &str = "pty_01jv0000000000000000000002";
pub(crate) const PHONE: &str = "phone:+251911223344";

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What the phone of the payer signs for 500.00 and no charges.
pub(crate) fn confirmation(minor: u64, quote: u32) -> (String, String) {
    confirmation_on(minor, quote, Channel::App, PHONE, MovementType::P2pTransfer)
}

pub(crate) fn confirmation_on(
    minor: u64,
    quote: u32,
    channel: Channel,
    to: &str,
    movement: MovementType,
) -> (String, String) {
    let payment = Payment {
        movement,
        step: Step::Order,
        amount: Money::new(minor, w("ETB")).unwrap(),
        payee: Payee::new(w(to), None).unwrap(),
        name: PayeeName::Confirmed(w("Abebe Bikila")),
        charges: Money::new(0, w("ETB")).unwrap(),
        exchange: None,
        date: None,
        from: None,
    };
    let binding = Binding {
        reference: Reference::Quote(w(&format!("qte_01jv00000000000000000000{quote:02}"))),
        until: Instant::from_millis(4_000_000_000_000).unwrap(),
    };
    let content = content(&payment, &binding, channel).unwrap();
    let to = content.row(RowKey::ToAccount).unwrap().write();
    (content.write().unwrap(), to)
}

pub(crate) struct Phone(pub(crate) EcdsaKeyPair);

/// How a confirmation is made.
pub(crate) struct How<'a> {
    pub(crate) pin: Option<(&'a str, proofs::PinChannel)>,
    pub(crate) signed: bool,
    pub(crate) release: &'a str,
}

impl How<'_> {
    pub(crate) const FINGER: How<'static> = How {
        pin: None,
        signed: true,
        release: "rel-1",
    };
}

impl Phone {
    pub(crate) fn new() -> Self {
        Self(EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap())
    }

    pub(crate) fn public(&self) -> Vec<u8> {
        self.0.public_key().as_ref().to_vec()
    }

    /// The sealed evidence of §2.2. A PIN proof comes from the key `pin.0` of the PIN service.
    pub(crate) fn evidence(&self, content: &str, how: &How<'_>) -> String {
        let shown = proofs::Shown {
            release: w(how.release),
            language: w("en"),
            lines: proofs::Hash::of(b"lines"),
        }
        .write()
        .unwrap();
        let signed = SignedBytes::new(&w(support::CELL), content.as_bytes(), shown.as_bytes());
        let thumbprint = proofs::PersonKey::new(&self.public()).unwrap().thumbprint();
        let mut members = vec![
            ("content", content.to_owned()),
            ("shown", shown),
            ("challenge", signed.challenge().write()),
            ("device", "device-1".to_owned()),
            (
                "method",
                if how.pin.is_some() {
                    "pin"
                } else {
                    "signature"
                }
                .to_owned(),
            ),
        ];
        if how.signed {
            let signature: [u8; 64] = self
                .0
                .sign(&SystemRandom::new(), signed.as_bytes())
                .unwrap()
                .as_ref()
                .try_into()
                .unwrap();
            members.push(("key", thumbprint.write()));
            members.push(("signature", PhoneSignature::from(signature).write()));
        }
        if let Some((kid, channel)) = how.pin {
            let body = PinProof {
                subject: w(PAYER),
                purpose: PinPurpose::Approve,
                signed_hash: signed.hash(),
                channel,
                device: w("device-1"),
                set_at: Instant::from_millis(1).unwrap(),
                set_by: PinWay::First,
            };
            let times = (
                Instant::from_millis(1000).unwrap(),
                Instant::from_millis(301_000).unwrap(),
            );
            let key = TestKey::new(kid, if kid == "pin" { 4 } else { 9 });
            let statement = pin_stamp().sign(&key, "pin-1", times, &body).unwrap();
            members.push(("pin_proof", statement));
            if channel == proofs::PinChannel::Ussd {
                members.push(("to_name", "Abebe Bikila".to_owned()));
            }
        }
        let mut proof = Object::new();
        for (name, value) in members {
            proof.put(name, Value::Text(value)).unwrap();
        }
        hex(&seal(proof.write().as_bytes()))
    }

    pub(crate) fn sealed(&self, content: &str) -> String {
        self.evidence(content, &How::FINGER)
    }
}

/// Accounts 1 (payer), 2 (payee), 3 (settlement, of nobody) and the payer's key.
pub(crate) async fn world(settings: Settings) -> (World, Phone) {
    let world = World::new(settings).await;
    let phone = Phone::new();
    world
        .owner
        .execute(
            "INSERT INTO watch.person_key VALUES ($1, $2, 'approval')",
            &[&PAYER, &phone.0.public_key().as_ref()],
        )
        .await
        .unwrap();
    let (_, to) = confirmation(1, 1);
    let account = |n: u32, owner: &str| {
        format!(
            "INSERT INTO ledger.account VALUES ('{}', {owner}, 'ETB', {{c}})",
            uuid(n)
        )
    };
    let statements = [
        account(1, &format!("'{PAYER}'")),
        account(2, &format!("'{PAYEE}'")),
        account(3, "NULL"),
        format!(
            "INSERT INTO wallet.wallet VALUES ('{}', '{to}', '{}', {{c}})",
            uuid(50),
            uuid(2)
        ),
    ];
    world.cell_tx("engine", &statements).await;
    (world, phone)
}

/// A journal of `amount` from `source` to `destination`, as movement `n` of this type.
pub(crate) fn journal(
    n: u32,
    kind: &str,
    source: u32,
    destination: u32,
    amount: u64,
) -> Vec<String> {
    let (movement, journal) = (uuid(1000 + n), uuid(2000 + n));
    let (from, to) = (uuid(source), uuid(destination));
    let party = if source == 3 { PAYEE } else { PAYER };
    let line = |no: u32, account: &str, side: &str| {
        format!(
            "INSERT INTO ledger.line VALUES ('{journal}', {no}, '{account}', '{side}', {amount}, 'ETB', {}, {{c}})",
            n * 10 + no
        )
    };
    vec![
        format!(
            "INSERT INTO movement.movement VALUES ('{movement}', '{kind}', '{party}', '{from}', '{to}', \
             '{PAYEE}', 'ETB', {amount}, {amount}, 1000, {{c}})"
        ),
        format!("INSERT INTO ledger.journal VALUES ('{journal}', '{movement}', NULL, {{c}})"),
        line(1, &from, "debit"),
        line(2, &to, "credit"),
    ]
}

pub(crate) fn proof(n: u32, sealed: &str) -> String {
    format!(
        "INSERT INTO kit.sealed_proofs VALUES ('{}', '\\x{sealed}', {{c}})",
        uuid(1000 + n)
    )
}

pub(crate) async fn verdict(world: &World, n: u32) -> String {
    world
        .text(&format!(
            "SELECT verdict FROM watch.movement WHERE id = '{}'",
            uuid(1000 + n)
        ))
        .await
}

pub(crate) async fn available(world: &World, account: u32) -> String {
    world
        .text(&format!(
            "SELECT available FROM watch.account_view WHERE account = '{}'",
            uuid(account)
        ))
        .await
}
