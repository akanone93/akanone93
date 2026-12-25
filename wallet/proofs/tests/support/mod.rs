// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keys, samples and makers of wrong statements for the tests. The keys are the published ones of
//! RFC 6979 A.2.5, RFC 7515 A.3 and RFC 8032 §7.1, so nobody can take them for real ones.

#![allow(
    dead_code,
    unreachable_pub,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

pub mod cases;
pub mod confirm;
pub mod evidence;
pub mod files;
pub mod judge;
pub mod meaning;
pub mod permitted;
pub mod person;
pub mod registrations;
pub mod samples;
pub mod staff_keys;
pub mod stops;
pub mod values;
pub mod wrong;
pub mod wrong_bodies;
pub mod wrong_cases;
pub mod wrong_persons;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, Ed25519KeyPair};
use proofs::{
    Algorithm, CellId, Common, Env, Expected, Instant, Key, Keys, Kind, Refusal, Statement,
    Tolerance, Unchecked, Word,
};

#[allow(unused_imports, reason = "no test program needs all of them")]
pub use judge::{Judged, Register};
#[allow(unused_imports, reason = "no test program needs all of them")]
pub use samples::{PERMIT_ID, Visitor, every_type, instruction, permit};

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

/// The random source that the library asks for when it signs with ES256. The keys here are
/// published ones, so nothing depends on it.
#[expect(
    clippy::disallowed_methods,
    reason = "the library signs with ES256 only with a random source; these keys protect nothing"
)]
fn random_source() -> SystemRandom {
    SystemRandom::new()
}

impl TestKey {
    pub fn sign(&self, bytes: &[u8]) -> [u8; 64] {
        let (private, public) = (unhex(self.private), unhex(self.public));
        let signature = match self.alg {
            Algorithm::Es256 => EcdsaKeyPair::from_private_key_and_public_key(
                &ECDSA_P256_SHA256_FIXED_SIGNING,
                &private,
                &public,
            )
            .unwrap()
            .sign(&random_source(), bytes)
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
            Env::Live,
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
        let mut signature = self.sign(signed.as_bytes());
        if self.alg == Algorithm::Es256 {
            signature = with_s(signature, false);
        }
        format!("{signed}.{}", base64url(&signature))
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
        draft.sign(&signature).unwrap()
    }
}

/// The order of P-256.
const ORDER: &str = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551";

/// Gives an ES256 signature the high or the low one of its two values of `s`. Both fit the same
/// key and bytes. It calculates by hand, digit by digit, and not with the library.
pub fn with_s(mut signature: [u8; 64], high: bool) -> [u8; 64] {
    let order = unhex(ORDER);
    let (_, s) = signature.split_at_mut(32);
    let mut other = vec![0_u8; 32];
    let mut borrow = 0_i16;
    for place in (0..32).rev() {
        let digit = i16::from(order[place]) - i16::from(s[place]) - borrow;
        borrow = i16::from(digit < 0);
        other[place] = u8::try_from(digit.rem_euclid(256)).unwrap();
    }
    if (s.to_vec() > other) != high {
        s.copy_from_slice(&other);
    }
    signature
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
    text(unbase64url_bytes(letters))
}

pub fn unbase64url_bytes(letters: &str) -> Vec<u8> {
    let six = |letter| format!("{:06b}", LETTERS.find(letter).unwrap()).into_bytes();
    let bits: Vec<u8> = letters.chars().flat_map(six).collect();
    let whole = bits.chunks(8).filter(|bits| bits.len() == 8);
    whole.map(|bits| number(bits, 2)).collect()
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

/// Whether a statement of this type needs a second signature.
pub fn needs_two<T: Kind>() -> bool {
    T::TYP == "wallet-staff-keys"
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
        tolerance: Tolerance::default(),
    }
}

/// Checks with everything as expected, for a receiver that has seen nothing before.
pub fn accept<T: Judged>(text: &str, keys: &Keys) -> Result<T, Refusal> {
    let cell = w(CELL);
    let text = Statement::received(text.to_owned());
    let checked = T::judge(text, None, &expected(&cell), keys, Register::First)?;
    Ok(checked.body().clone())
}

/// The text of a right permit.
pub fn right(key: &TestKey) -> String {
    key.make(&common(PERMIT_ID), &permit()).as_str().to_owned()
}
