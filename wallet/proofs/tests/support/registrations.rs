// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Public keys that somebody wants to register, right ones and wrong ones.

use proofs::{Algorithm, Word as _};

use super::{CELL, ED25519, ISSUER, OTHER_CELL, OTHER_P256, P256, STRANGER, unhex};

pub struct Registration {
    pub name: String,
    pub expect: &'static str,
    pub alg: Algorithm,
    pub public: Vec<u8>,
    pub iss: String,
    pub cell: &'static str,
    pub env: &'static str,
}

fn key(name: &str, expect: &'static str, alg: Algorithm, public: &[u8]) -> Registration {
    Registration {
        name: name.to_owned(),
        expect,
        alg,
        public: public.to_vec(),
        iss: ISSUER.to_owned(),
        cell: CELL,
        env: "live",
    }
}

/// Points of Ed25519 of order 1, 2, 4 and 8, and two that are written with the wrong sign of zero.
const SMALL_ORDER: [&str; 10] = [
    "0100000000000000000000000000000000000000000000000000000000000000",
    "0100000000000000000000000000000000000000000000000000000000000080",
    "ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
    "0000000000000000000000000000000000000000000000000000000000000000",
    "0000000000000000000000000000000000000000000000000000000000000080",
    "26e8958fc2b227b045c3f489f2ef98f0d5dfac05d3c63339b13802886d53fc05",
    "26e8958fc2b227b045c3f489f2ef98f0d5dfac05d3c63339b13802886d53fc85",
    "c7176a703d4dd84fba3c0b760d10670f2a2053fa2c39ccc64ec7fd7792ac037a",
    "c7176a703d4dd84fba3c0b760d10670f2a2053fa2c39ccc64ec7fd7792ac03fa",
];

/// Texts of Ed25519 whose number is the modulus or more, which is a second text of a point.
const SECOND_TEXT: [&str; 3] = [
    "edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "eeffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
];

/// The 32 bytes of Ed25519 with this `y`.
fn edwards(y: u8) -> [u8; 32] {
    let mut bytes = [0; 32];
    bytes[0] = y;
    bytes
}

pub fn registrations() -> Vec<Registration> {
    let mut all = edwards_keys();
    all.extend(curve_keys());
    all.extend(homes());
    all
}

fn edwards_keys() -> Vec<Registration> {
    let ed = Algorithm::EdDsa;
    let mut all = vec![
        key("an Ed25519 key", "ok", ed, &unhex(ED25519.public)),
        key("another Ed25519 key", "ok", ed, &unhex(STRANGER.public)),
        key("one byte", "key", ed, &[9]),
        key("31 bytes", "key", ed, &unhex(ED25519.public)[..31]),
        key(
            "33 bytes",
            "key",
            ed,
            &[unhex(ED25519.public), vec![0]].concat(),
        ),
        key(
            "an Ed25519 key that is a point of P-256",
            "key",
            ed,
            &unhex(P256.public),
        ),
    ];
    for y in [3, 4, 5, 6, 9, 10, 14, 15, 16, 18, 19] {
        all.push(key(
            &format!("an Ed25519 point with y = {y}"),
            "ok",
            ed,
            &edwards(y),
        ));
    }
    for y in [2, 7, 8, 11, 12, 13, 17, 20, 22] {
        all.push(key(
            &format!("no point of Ed25519 has y = {y}"),
            "key",
            ed,
            &edwards(y),
        ));
    }
    for (place, point) in SMALL_ORDER.iter().enumerate() {
        all.push(key(
            &format!("a point of small order, {place}"),
            "key",
            ed,
            &unhex(point),
        ));
    }
    for (place, point) in SECOND_TEXT.iter().enumerate() {
        all.push(key(
            &format!("a second text of a point, {place}"),
            "key",
            ed,
            &unhex(point),
        ));
    }
    all
}

fn curve_keys() -> Vec<Registration> {
    let es = Algorithm::Es256;
    let right = unhex(P256.public);
    let changed = |place: usize, value: u8| {
        let mut bytes = right.clone();
        bytes[place] = value;
        bytes
    };
    // The last byte of `y` is odd, so 7 is the first byte of the form that says both.
    let odd = right[64] % 2;
    let short = [vec![2 + odd], right[1..33].to_vec()].concat();
    vec![
        key("a P-256 key", "ok", es, &right),
        key("another P-256 key", "ok", es, &unhex(OTHER_P256.public)),
        key("a P-256 key without the first byte", "key", es, &right[1..]),
        key("a P-256 key in the short form", "key", es, &short),
        key(
            "a P-256 key in the form that says both",
            "key",
            es,
            &changed(0, 6 + odd),
        ),
        key(
            "a P-256 key with another first byte",
            "key",
            es,
            &changed(0, 5),
        ),
        key(
            "a point beside the curve",
            "key",
            es,
            &changed(64, right[64] ^ 1),
        ),
        key(
            "the point zero",
            "key",
            es,
            &[&[4_u8], [0; 64].as_slice()].concat(),
        ),
        key("the point at infinity", "key", es, &[0]),
        key(
            "a P-256 key with a byte more",
            "key",
            es,
            &[right.clone(), vec![0]].concat(),
        ),
        key(
            "a P-256 key that is one of Ed25519",
            "key",
            es,
            &unhex(ED25519.public),
        ),
    ]
}

/// The name of a part says to which cell and environment it belongs.
fn homes() -> Vec<Registration> {
    let line = |name, expect, iss: String, cell, env| Registration {
        iss,
        cell,
        env,
        ..key(name, expect, Algorithm::EdDsa, &unhex(ED25519.public))
    };
    let part = |home: &str| format!("spiffe://{home}/guard");
    vec![
        line(
            "a part of the test",
            "ok",
            part(&format!("{CELL}.test")),
            CELL,
            "test",
        ),
        line(
            "an issuer that is no part",
            "ok",
            "technical-user-1".into(),
            OTHER_CELL,
            "test",
        ),
        line(
            "a part of another cell",
            "issuer",
            ISSUER.into(),
            OTHER_CELL,
            "live",
        ),
        line(
            "a part of another environment",
            "issuer",
            ISSUER.into(),
            CELL,
            "test",
        ),
        line(
            "a cell whose name goes on",
            "issuer",
            part(&format!("{CELL}.live2")),
            CELL,
            "live",
        ),
        line(
            "a part without a cell",
            "issuer",
            part("live"),
            CELL,
            "live",
        ),
    ]
}

/// Where the file and the list of this program must agree.
pub fn facts(line: &Registration) -> [(&'static str, String); 7] {
    [
        ("alg", line.alg.write()),
        ("cell", line.cell.to_owned()),
        ("env", line.env.to_owned()),
        ("expect", line.expect.to_owned()),
        ("iss", line.iss.clone()),
        ("name", line.name.clone()),
        ("public_hex", super::files::hex(&line.public)),
    ]
}
