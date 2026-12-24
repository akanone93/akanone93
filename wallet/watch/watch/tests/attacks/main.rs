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
    missing_docs
)]

mod money;
mod parts;
mod support;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use proofs::{
    Binding, Channel, Instant, Money, MovementType, Object, Payee, PayeeName, Payment, Reference,
    RowKey, SignedBytes, Step, Value, content,
};
use support::{World, seal, uuid, w};
use wallet_watch::Settings;

pub(crate) const PAYER: &str = "pty_01jv0000000000000000000001";
pub(crate) const PAYEE: &str = "pty_01jv0000000000000000000002";
pub(crate) const PHONE: &str = "phone:+251911223344";

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What the phone of the payer signs for 500.00 and no charges.
pub(crate) fn confirmation(minor: u64, quote: u32) -> (String, String) {
    let payment = Payment {
        movement: MovementType::P2pTransfer,
        step: Step::Order,
        amount: Money::new(minor, w("ETB")).unwrap(),
        payee: Payee::new(w(PHONE), None).unwrap(),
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
    let content = content(&payment, &binding, Channel::App).unwrap();
    let to = content.row(RowKey::ToAccount).unwrap().write();
    (content.write().unwrap(), to)
}

pub(crate) struct Phone(EcdsaKeyPair);

impl Phone {
    pub(crate) fn new() -> Self {
        Self(EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap())
    }

    pub(crate) fn sealed(&self, content: &str) -> String {
        let signed = SignedBytes::new(&w(support::CELL), content.as_bytes(), b"{}");
        let signature = self
            .0
            .sign(&SystemRandom::new(), signed.as_bytes())
            .unwrap();
        let mut proof = Object::new();
        for (name, value) in [
            ("content", content.to_owned()),
            ("shown", "{}".to_owned()),
            ("key", hex(self.0.public_key().as_ref())),
            ("signature", hex(signature.as_ref())),
        ] {
            proof.put(name, Value::Text(value)).unwrap();
        }
        hex(&seal(proof.write().as_bytes()))
    }
}

/// Accounts 1 (payer), 2 (payee), 3 (settlement, of nobody) and the payer's key.
pub(crate) async fn world(settings: Settings) -> (World, Phone) {
    let world = World::new(settings).await;
    let phone = Phone::new();
    world
        .owner
        .execute(
            "INSERT INTO watch.person_key VALUES ($1, $2)",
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
