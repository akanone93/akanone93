// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A small cell for tests: engine, watch, PIN service, connector, gate, phones and staff, each with
//! a fixed key.

use std::collections::BTreeMap;

use aws_lc_rs::agreement::{ECDH_P256, PrivateKey};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_ASN1_SIGNING, ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair,
};
use proofs::{
    Act, Algorithm, Amount, Binding, Channel, Common, Currency, Draft, Env, Exit, Hash, Instant,
    Instruction, Key, Keys, Kind, Language, Money, MovementType, Name, Ordered, Owner, PartyId,
    PersonKey, ProofClass, Release, Releases, ServiceLevel, Shown, SignedBytes, Text, Word,
    content,
};

use crate::decision::facts::Registers;
use crate::decision::settle::{Books, Cover as Covered, Heard};
use crate::decision::stops::Stops;
use crate::home::Part;
use crate::policy::{Cap, CapKind, CapOf, CapValue, Policy, PolicyContent};
use crate::request::{Confirmation, ConfirmationMethod, Evidence, PermitRequest};
use crate::staff::StaffList;
use crate::time::{DAY, HOUR, MINUTE, SECOND, after, before};

pub(crate) use super::cell::Cell;

/// 2026-12-23, 12:00:00 UTC, a Wednesday.
pub(crate) const NOON: u64 = 1_798_027_200_000;
pub(crate) const CONNECTOR: &str = "network-one";
pub(crate) const RELEASE: &str = "release-one";

pub(crate) fn noon() -> Instant {
    Instant::from_millis(NOON).unwrap()
}

/// An ID of this kind with this number.
pub(crate) fn id<T: Word>(prefix: &str, n: u64) -> T {
    T::read(&format!("{prefix}_01jv{n:022}")).unwrap()
}

pub(crate) fn party(n: u64) -> PartyId {
    id("pty", n)
}

pub(crate) fn text(text: &str) -> Text {
    Text::read(text).unwrap()
}

pub(crate) fn money(minor: u64) -> Money {
    Money::new(minor, etb()).unwrap()
}

pub(crate) fn etb() -> Currency {
    Currency::read("ETB").unwrap()
}

/// A key of P-256 that is always the same for one number. No key of a test is used elsewhere.
pub(crate) struct Pair {
    fixed: EcdsaKeyPair,
    asn1: EcdsaKeyPair,
    pub(crate) public: Vec<u8>,
}

impl Pair {
    pub(crate) fn new(n: u8) -> Self {
        let mut private = [7; 32];
        private[31] = n;
        let agrees = PrivateKey::from_private_key(&ECDH_P256, &private).unwrap();
        let public = agrees.compute_public_key().unwrap().as_ref().to_vec();
        let pair = |algorithm| {
            EcdsaKeyPair::from_private_key_and_public_key(algorithm, &private, &public).unwrap()
        };
        Self {
            fixed: pair(&ECDSA_P256_SHA256_FIXED_SIGNING),
            asn1: pair(&ECDSA_P256_SHA256_ASN1_SIGNING),
            public: public.clone(),
        }
    }

    pub(crate) fn sign(&self, bytes: &[u8]) -> [u8; 64] {
        let signature = self.fixed.sign(&SystemRandom::new(), bytes).unwrap();
        signature.as_ref().try_into().unwrap()
    }

    pub(crate) fn sign_asn1(&self, bytes: &[u8]) -> Vec<u8> {
        let signature = self.asn1.sign(&SystemRandom::new(), bytes).unwrap();
        signature.as_ref().to_vec()
    }

    pub(crate) fn thumbprint(&self) -> Hash {
        PersonKey::new(&self.public).unwrap().thumbprint()
    }
}

/// Another part of the cell: it can sign statements of its type.
pub(crate) struct Peer {
    pub(crate) identity: String,
    pair: Pair,
    kid: String,
}

impl Peer {
    pub(crate) fn new(name: &str, n: u8) -> Self {
        Self {
            identity: identity(name),
            pair: Pair::new(n),
            kid: format!("{name}-1"),
        }
    }

    pub(crate) fn public(&self) -> Vec<u8> {
        self.pair.public.clone()
    }

    pub(crate) fn sign_bytes(&self, bytes: &[u8]) -> Vec<u8> {
        self.pair.sign(bytes).to_vec()
    }

    /// The same part with another key, under another key ID.
    pub(crate) fn second_key(name: &str, n: u8) -> Self {
        let kid = format!("{name}-{n}");
        Self {
            kid,
            ..Self::new(name, n)
        }
    }

    pub(crate) fn key<T: Kind>(&self) -> Key {
        let public = &self.pair.public;
        let (cell, alg) = (id("cel", 0), Algorithm::Es256);
        let (kid, iss) = (text(&self.kid), text(&self.identity));
        Key::new::<T>(kid, alg, iss, cell, Env::Test, public).unwrap()
    }

    pub(crate) fn part<T: Kind>(&self) -> Part {
        let key = self.key::<T>();
        Part {
            identity: self.identity.clone(),
            keys: Keys::new(vec![key]).unwrap(),
        }
    }

    pub(crate) fn common(&self, jti: &str, iat: Instant, exp: Instant) -> Common {
        Common {
            iss: text(&self.identity),
            aud: vec![text(&identity("guard"))],
            cell: id("cel", 0),
            env: Env::Test,
            iat,
            exp,
            jti: text(jti),
        }
    }

    pub(crate) fn sign<T: Kind>(&self, common: &Common, body: &T) -> String {
        self.try_sign(common, body).unwrap()
    }

    /// None where the library refuses to write such a statement.
    pub(crate) fn try_sign<T: Kind>(&self, common: &Common, body: &T) -> Option<String> {
        let draft = Draft::new(Algorithm::Es256, &text(&self.kid), common, body).ok()?;
        let signature = self.pair.sign(draft.bytes());
        Some(draft.sign(&signature).ok()?.as_str().to_owned())
    }
}

pub(crate) fn identity(name: &str) -> String {
    let cell: proofs::CellId = id("cel", 0);
    format!("spiffe://{}.{}/{name}", cell.write(), Env::Test.write())
}

/// A phone with its two keys, or with one of them.
pub(crate) struct Phone {
    pub(crate) person: PartyId,
    pub(crate) approval: Pair,
    pub(crate) device: Pair,
}

impl Phone {
    pub(crate) fn new(n: u8) -> Self {
        Self {
            person: party(u64::from(n)),
            approval: Pair::new(100 + n),
            device: Pair::new(150 + n),
        }
    }

    pub(crate) fn confirm<A: Act>(&self, facts: &A, binding: &Binding) -> Confirmation {
        self.sign(
            content(facts, binding, Channel::App)
                .unwrap()
                .write()
                .unwrap(),
        )
    }

    pub(crate) fn sign(&self, content: String) -> Confirmation {
        let shown = shown();
        let bytes = SignedBytes::new(&id("cel", 0), content.as_bytes(), shown.as_bytes());
        Confirmation {
            method: ConfirmationMethod::Signature,
            challenge: bytes.challenge(),
            signature: Some(self.approval.sign(bytes.as_bytes())),
            key: Some(self.approval.thumbprint()),
            device: text("device-1"),
            pin_proof: None,
            to_name: None,
            content,
            shown,
        }
    }
}

pub(crate) fn shown() -> String {
    Shown {
        release: text(RELEASE),
        language: Language::read("en").unwrap(),
        lines: Hash::of(b"what the person saw"),
    }
    .write()
    .unwrap()
}

pub(crate) const TO: &str = "phone:+251911223344";

/// What the engine asks for if a test changes nothing.
pub(crate) fn instruct(now: Instant, n: u64) -> Instruction {
    Instruction {
        movement: Ordered::Movement(id("mov", n)),
        act: text(&MovementType::InstantOut.write()),
        exit: Exit::Network,
        connector: Some(text(CONNECTOR)),
        op: Some(text("pay")),
        request_key: text(&format!("request-{n}")),
        amount: Amount::new(50_000).unwrap(),
        currency: etb(),
        from: id("lac", 1),
        to: text(TO),
        payer: Owner::Party(party(1)),
        class: ProofClass::Person,
        not_after: after(now, 10 * MINUTE),
    }
}

pub(crate) fn hash_of(statement: &str) -> Hash {
    Hash::of(statement.as_bytes())
}

pub(crate) fn asks(instruction: String, evidence: Vec<Evidence>) -> PermitRequest {
    PermitRequest {
        instruction,
        evidence,
        payee_statement: None,
        hold_statement: None,
        ended_attempt: None,
    }
}

pub(crate) fn releases() -> Releases {
    Releases::new(vec![Release {
        digest: text(RELEASE),
        languages: vec![Language::read("en").unwrap()],
    }])
    .unwrap()
}

pub(crate) fn registers() -> Registers {
    Registers {
        version: 1,
        keys: BTreeMap::new(),
        releases: releases(),
        staff: StaffList::default(),
        quiet: BTreeMap::new(),
        stops: Stops {
            level: ServiceLevel::Normal,
            gap: false,
            held: Vec::new(),
        },
        mandate: None,
        rule: None,
        destination: None,
        labels: BTreeMap::new(),
        debits: None,
        policy: policy(),
    }
}

/// Money of person 1 is proven, and the watch has spoken a second ago.
pub(crate) fn books(owner: PartyId) -> Books {
    let at = before(noon(), SECOND);
    Books {
        last: Some(at),
        heard: Some(Heard { at, received: at }),
        cover: Some(Covered {
            account: id("lac", 1),
            owner: Owner::Party(owner),
            currency: etb(),
            available: 100_000_000,
            outstanding: 0,
            batch: 7,
        }),
        ..Books::default()
    }
}

pub(crate) fn cap(kind: CapKind, of: CapOf, value: u64, reduced: u64) -> Cap {
    Cap {
        kind,
        of,
        value: CapValue::Amount(money(value)),
        reduced: CapValue::Amount(money(reduced)),
    }
}

fn number(kind: CapKind, of: CapOf, value: u32, reduced: u32) -> Cap {
    Cap {
        kind,
        of,
        value: CapValue::Count(value),
        reduced: CapValue::Count(reduced),
    }
}

/// A first policy within the bounds: a daily product limit of 100,000.00.
pub(crate) fn policy_content() -> PolicyContent {
    use proofs::Closed as _;
    let mut caps = Vec::new();
    for class in ProofClass::ALL {
        if *class != ProofClass::Debit {
            caps.push(cap(
                CapKind::Single,
                CapOf::Class(*class),
                12_000_000,
                3_000_000,
            ));
        }
    }
    for exit in Exit::ALL {
        let of = CapOf::Exit(*exit);
        caps.push(cap(CapKind::ExitMinute, of, 50_000_000, 10_000_000));
        caps.push(cap(CapKind::ExitHour, of, 300_000_000, 100_000_000));
        caps.push(cap(CapKind::ExitDay, of, 1_000_000_000, 750_000_000));
        caps.push(number(CapKind::ExitMinute, of, 100, 20));
    }
    for movement in MovementType::ALL {
        caps.push(cap(
            CapKind::RuleDay,
            CapOf::Type(*movement),
            60_000_000,
            30_000_000,
        ));
    }
    let all = CapOf::All;
    caps.extend([
        cap(CapKind::PartyDay, all, 12_000_000, 3_000_000),
        cap(CapKind::QuietDay, all, 1_000_000, 1_000_000),
        cap(CapKind::UssdDay, all, 2_000_000, 1_000_000),
        cap(CapKind::DestinationDay, all, 60_000_000, 12_000_000),
        cap(CapKind::RegisteredDay, all, 400_000_000, 200_000_000),
        cap(CapKind::StaffDay, all, 500_000_000, 0),
        number(CapKind::NewKeysHour, all, 5, 1),
    ]);
    PolicyContent {
        quiet_period: 72 * HOUR,
        destination_wait: 24 * HOUR,
        staff_step: vec![money(10_000_000)],
        loosen_wait: 24 * HOUR,
        cover_wait: 3 * SECOND,
        cover_allowance: vec![money(500_000)],
        watch_silence: 10 * MINUTE,
        watch_silence_stop: HOUR,
        card_deadline: 300,
        sign_rate: 1800,
        two_proofs_from: [ProofClass::Person, ProofClass::Company, ProofClass::Code]
            .map(|class| (class, money(1_000_000_000_000)))
            .into_iter()
            .chain([(ProofClass::Person, dollars(1_000_000_000_000))])
            .collect(),
        caps,
    }
}

fn dollars(minor: u64) -> proofs::Money {
    proofs::Money::new(minor, proofs::Currency::read("USD").unwrap()).unwrap()
}

pub(crate) fn policy() -> Policy {
    let content = policy_content();
    Policy {
        version: 1,
        digest: Hash::of(content.complete().unwrap().as_bytes()),
        content,
        effective_at: Some(before(noon(), DAY)),
    }
}

pub(crate) fn name(text: &str) -> Name {
    Name::read(text).unwrap()
}
