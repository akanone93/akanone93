// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keys, samples and makers of wrong statements for the tests. The keys are the published ones of
//! RFC 6979 A.2.5, RFC 7515 A.3 and RFC 8032 §7.1, so nobody can take them for real ones.

#![allow(
    dead_code,
    unreachable_pub,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

pub mod confirm;
pub mod evidence;
pub mod permitted;
pub mod person;

use std::path::PathBuf;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, Ed25519KeyPair};
use proofs::{
    Algorithm, Amount, CardAsk, CardSeen, CellId, Common, Connector, Cover, Covered, Env, Exit,
    Expected, Gate, Hash, HoldSeen, InboundSeen, Instant, Instruction, Key, Keys, Kind, Match,
    Object, OutcomeSeen, PayeeSeen, Permit, PersonSeen, PersonWay, ProofClass, Refusal, Root,
    Scope, Seen, SeenResult, ServiceLevel, Statement, Stop, StopAction, Unchecked, Usage, Value,
    Witness, Word,
};

pub const CELL: &str = "cel_01jv0000000000000000000000";
pub const OTHER_CELL: &str = "cel_01jv0000000000000000000001";
pub const ISSUER: &str = "spiffe://cel_01jv0000000000000000000000.live/guard";
pub const AUDIENCE: &str = "spiffe://cel_01jv0000000000000000000000.live/engine";
pub const TAP: &str = "spiffe://cel_01jv0000000000000000000000.live/tap";
pub const MADE: &str = "2026-12-22T09:15:04.120Z";
pub const ENDS: &str = "2026-12-23T09:15:04.120Z";

/// Reads a value whose text is known to be right.
pub fn w<W: Word>(text: &str) -> W {
    W::read(text).unwrap_or_else(|_| panic!("a wrong sample: {text}"))
}

pub struct TestKey {
    pub kid: &'static str,
    pub alg: Algorithm,
    pub private: &'static str,
    pub public: &'static str,
}

pub const P256: TestKey = TestKey {
    kid: "test-only-p256",
    alg: Algorithm::Es256,
    private: "c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721",
    public: "0460fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb6\
             7903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299",
};

pub const OTHER_P256: TestKey = TestKey {
    kid: "test-only-other-p256",
    alg: Algorithm::Es256,
    private: "8e9b109e719098bf980487df1f5d77e9cb29606ebed2263b5f57c213df84f4b2",
    public: "047fcdce2770f6c45d4183cbee6fdb4b7b580733357be9ef13bacf6e3c7bd15445\
             c7f144cd1bbd9b7e872cdfedb9eeb9f4b3695d6ea90b24ad8a4623288588e5ad",
};

pub const ED25519: TestKey = TestKey {
    kid: "test-only-ed25519",
    alg: Algorithm::EdDsa,
    private: "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
    public: "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
};

pub const STRANGER: TestKey = TestKey {
    kid: "test-only-stranger",
    alg: Algorithm::EdDsa,
    private: "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb",
    public: "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c",
};

impl TestKey {
    #[expect(
        clippy::disallowed_methods,
        reason = "the library that signs in the tests asks for a random source"
    )]
    pub fn sign(&self, bytes: &[u8]) -> [u8; 64] {
        let (private, public) = (unhex(self.private), unhex(self.public));
        let signature = match self.alg {
            Algorithm::Es256 => EcdsaKeyPair::from_private_key_and_public_key(
                &ECDSA_P256_SHA256_FIXED_SIGNING,
                &private,
                &public,
            )
            .unwrap()
            .sign(&SystemRandom::new(), bytes)
            .unwrap(),
            Algorithm::EdDsa => Ed25519KeyPair::from_seed_and_public_key(&private, &public)
                .unwrap()
                .sign(bytes),
        };
        signature.as_ref().try_into().unwrap()
    }

    pub fn entry<T: Kind>(&self, issuer: &str, cell: &str) -> Key {
        Key::new::<T>(
            w(self.kid),
            self.alg,
            w(issuer),
            w(cell),
            &unhex(self.public),
        )
        .unwrap()
    }

    pub fn keys<T: Kind>(&self) -> Keys {
        Keys::new(vec![self.entry::<T>(ISSUER, CELL)]).unwrap()
    }

    /// Signs any header and payload, also wrong ones.
    pub fn sign_raw(&self, header: &str, payload: &str) -> String {
        let signed = format!(
            "{}.{}",
            base64url(header.as_bytes()),
            base64url(payload.as_bytes())
        );
        format!("{signed}.{}", base64url(&self.sign(signed.as_bytes())))
    }

    pub fn header(&self, typ: &str) -> String {
        format!(
            r#"{{"alg":"{}","kid":"{}","typ":"{typ}"}}"#,
            self.alg.write(),
            self.kid
        )
    }

    pub fn make<T: Kind>(&self, common: &Common, body: &T) -> Statement<Unchecked> {
        let draft = proofs::Draft::new(self.alg, &w(self.kid), common, body).unwrap();
        let signature = self.sign(draft.bytes());
        draft.sign(&signature)
    }
}

pub fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .map(|pair| number(pair, 16))
        .collect()
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap()
}

fn number(digits: &[u8], base: u32) -> u8 {
    u8::from_str_radix(std::str::from_utf8(digits).unwrap(), base).unwrap()
}

const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// An own, slow writer and reader, so that the tests do not judge the library by itself.
pub fn base64url(bytes: &[u8]) -> String {
    let mut bits: Vec<u8> = bytes
        .iter()
        .flat_map(|byte| format!("{byte:08b}").into_bytes())
        .collect();
    bits.resize(bits.len().next_multiple_of(6), b'0');
    let six = |bits| LETTERS.chars().nth(usize::from(number(bits, 2))).unwrap();
    bits.chunks(6).map(six).collect()
}

pub fn unbase64url(letters: &str) -> String {
    let six = |letter| format!("{:06b}", LETTERS.find(letter).unwrap()).into_bytes();
    let bits: Vec<u8> = letters.chars().flat_map(six).collect();
    let whole = bits.chunks(8).filter(|bits| bits.len() == 8);
    text(whole.map(|bits| number(bits, 2)).collect())
}

pub fn common(jti: &str) -> Common {
    Common {
        iss: w(ISSUER),
        aud: vec![w(TAP), w(AUDIENCE)],
        cell: w(CELL),
        env: Env::Live,
        iat: w(MADE),
        exp: w(ENDS),
        jti: w(jti),
    }
}

/// The common members that a statement with this body needs: length of life and audience.
pub fn common_of<T: Kind>(jti: &str, body: &T) -> Common {
    let mut common = common(jti);
    if let Some(life) = body.life() {
        let ends = common.iat.as_millis().checked_add(life).unwrap();
        common.exp = Instant::from_millis(ends).unwrap();
    }
    if T::TYP == "wallet-software" {
        common.aud = vec![w(CELL)];
    }
    common
}

/// The name by which the receiver of this type is meant.
pub fn audience_of<T: Kind>() -> &'static str {
    if T::TYP == "wallet-software" {
        CELL
    } else {
        AUDIENCE
    }
}

pub fn expected(cell: &CellId) -> Expected<'_> {
    Expected {
        issuer: ISSUER,
        audience: AUDIENCE,
        cell,
        env: Env::Live,
        now: w(MADE),
    }
}

/// Checks with everything as expected, for a receiver that has seen nothing before.
pub fn accept<T: Kind + Clone>(text: &str, keys: &Keys) -> Result<T, Refusal> {
    let cell = w(CELL);
    let checked =
        Statement::received(text.to_owned())
            .check::<T>(&expected(&cell), keys, |_| Usage::First)?;
    Ok(checked.body().clone())
}

pub const PERMIT_ID: &str = "prm_01jv0000000000000000000000";

pub fn permit() -> Permit {
    Permit {
        instruction: Hash::of(b"instruction"),
        request_key: w("key-1"),
        connector: Some(w("switch-1")),
        op: Some(w("transfer")),
        amount: Amount::new(50_000).unwrap(),
        currency: w("ETB"),
        to_hash: Hash::of(b"phone:+251911223344"),
    }
}

pub fn instruction() -> Instruction {
    Instruction {
        movement: w("mov_01jv0000000000000000000000"),
        act: w("send"),
        exit: Exit::Network,
        connector: Some(w("switch-1")),
        op: Some(w("transfer")),
        request_key: w("key-1"),
        amount: Amount::new(50_000).unwrap(),
        currency: w("ETB"),
        from: w("lac_01jv0000000000000000000000"),
        to: w("phone:+251911223344"),
        payer: w("pty_01jv0000000000000000000000"),
        class: ProofClass::Person,
        not_after: w(ENDS),
    }
}

fn connector(seen: Seen) -> Connector {
    Connector {
        connector: w("switch-1"),
        external_ref: w("ext-1"),
        raw_hash: Hash::of(b"message"),
        seen,
    }
}

/// Gets one sample of every type.
pub trait Visitor {
    fn visit<T: Kind + Clone + PartialEq>(&mut self, name: &str, jti: &str, body: T);
}

pub fn every_type(visitor: &mut impl Visitor) {
    visitor.visit("permit", PERMIT_ID, permit());
    let cash = Permit {
        connector: None,
        op: None,
        ..permit()
    };
    visitor.visit("permit for cash", PERMIT_ID, cash);
    let itr = "itr_01jv0000000000000000000000";
    visitor.visit("instruction", itr, instruction());
    let institution = w("ins_01jv0000000000000000000000");
    let cash = Instruction {
        exit: Exit::Cash,
        connector: None,
        op: None,
        ..instruction()
    };
    visitor.visit(
        "instruction for cash",
        itr,
        Instruction {
            payer: institution,
            ..cash
        },
    );
    let gate = Gate {
        instruction: Hash::of(b"instruction"),
        permit: Hash::of(b"permit"),
        request_hash: Hash::of(b"request"),
        answer_hash: Hash::of(b"answer"),
        status: w("accepted"),
        sent_at: w(MADE),
        answered_at: w(MADE),
    };
    visitor.visit("gate", "gate-1", gate);
    every_seen(visitor);
    let covered = Covered {
        account: w("lac_01jv0000000000000000000000"),
        owner: w("pty_01jv0000000000000000000000"),
        available: 0,
        last_line: 7,
    };
    visitor.visit(
        "cover",
        "cover-1",
        Cover {
            n: 0,
            permits: 41,
            accounts: vec![covered],
        },
    );
    let root = Root {
        chain: w("ledger"),
        n: 41,
        count: 7,
        head: Hash::of(b"head"),
        prev: Hash::of(b"prev"),
    };
    let Root {
        chain,
        n,
        count,
        head,
        prev,
    } = root.clone();
    visitor.visit("root", "root-1", root);
    visitor.visit(
        "witness",
        "witness-1",
        Witness {
            chain,
            n,
            count,
            head,
            prev,
        },
    );
    every_stop(visitor);
    person::every_person(visitor);
}

fn every_stop(visitor: &mut impl Visitor) {
    let stop = Stop {
        n: 41,
        action: StopAction::Stop,
        scope: Scope::Cell,
        level: Some(ServiceLevel::ReadOnly),
        reason: w("cover_missing"),
        until: None,
    };
    let stop_id = "stp_01jv0000000000000000000000";
    visitor.visit("stop of the cell", stop_id, stop.clone());
    for scope in [
        "exit:cash",
        "connector:switch-1",
        "part:engine",
        "module:cards",
        "party:pty_01jv0000000000000000000000",
        "account:lac_01jv0000000000000000000000",
        "key:guard-7",
        "release:sha256:00",
    ] {
        let until = Some(w(ENDS));
        let stop = Stop {
            scope: w(scope),
            level: None,
            until,
            ..stop.clone()
        };
        visitor.visit(
            &format!("stop of {}", scope.split(':').next().unwrap()),
            stop_id,
            stop,
        );
    }
}

fn every_seen(visitor: &mut impl Visitor) {
    let (amount, currency): (_, proofs::Currency) = (Amount::new(1).unwrap(), w("KWD"));
    let network_time: Instant = w("2026-12-22T09:15:03.000Z");
    let recognised = PersonSeen {
        subject: w("pty_01jv0000000000000000000000"),
        content: None,
        way: PersonWay::SignIn,
        network_time,
    };
    let kinds = [
        (
            "inbound",
            Seen::Inbound(InboundSeen {
                amount,
                currency: currency.clone(),
                to: w("number:471930582684"),
                from_hash: Hash::of(b"from"),
                network_time,
            }),
        ),
        (
            "payee",
            Seen::Payee(PayeeSeen {
                to_hash: Hash::of(b"to"),
                name_hash: Hash::of(b"name"),
                matched: Match::NotChecked,
            }),
        ),
        (
            "outcome",
            Seen::Outcome(OutcomeSeen {
                instruction: Hash::of(b"instruction"),
                permit: Hash::of(b"permit"),
                result: SeenResult::Unknown,
                network_time,
            }),
        ),
        (
            "hold",
            Seen::Hold(HoldSeen {
                account: w("account-1"),
                movement: w("mov_01jv0000000000000000000000"),
                amount,
                currency: currency.clone(),
                until: w(ENDS),
            }),
        ),
        (
            "card",
            Seen::Card(CardSeen {
                asks: CardAsk::Approval,
                card: w("card-1"),
                amount,
                currency,
                merchant_code: w("5411"),
                merchant_hash: Hash::of(b"shop"),
                entry: w("chip"),
            }),
        ),
        ("person", Seen::Person(recognised.clone())),
        (
            "person for a recovery",
            Seen::Person(PersonSeen {
                content: Some(Hash::of(b"recovery")),
                ..recognised
            }),
        ),
    ];
    for (name, seen) in kinds {
        visitor.visit(&format!("connector, {name}"), "seen-1", connector(seen));
    }
}

/// A file of the vectors.
pub fn vectors(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("vectors")
        .join(name)
}

/// A line of a file of the vectors.
pub fn row(members: &[(&str, &str)]) -> Object {
    let mut row = Object::new();
    for (name, value) in members {
        row.put(name, Value::Text((*value).to_owned())).unwrap();
    }
    row
}

pub fn key_row(key: &TestKey) -> Object {
    row(&[
        ("alg", &key.alg.write()),
        ("kid", key.kid),
        ("test_only_private_hex", key.private),
        ("public_hex", key.public),
        ("use", "tests only: a published key that protects nothing"),
    ])
}

/// The text of a right permit.
pub fn right(key: &TestKey) -> String {
    key.make(&common(PERMIT_ID), &permit()).as_str().to_owned()
}
