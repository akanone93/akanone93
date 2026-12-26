// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Seals envelopes as the runtime of the app and the gateway do, with the HPKE of `rustls`.

#![allow(
    clippy::decimal_bitwise_operands,
    dead_code,
    unreachable_pub,
    clippy::unwrap_used,
    clippy::missing_panics_doc,
    reason = "the numbers are written as the standard gives them; each test program uses a part of the shared helpers; helpers shared between test files; a failed step stops the test; test helpers stop the test"
)]

use proofs::Hash;
use rustls::crypto::aws_lc_rs::hpke::DH_KEM_P256_HKDF_SHA256_AES_256;
use rustls::crypto::hpke::{Hpke as _, HpkePublicKey};

/// What is sealed, and the readable members around it.
#[derive(Clone)]
pub struct Sheet {
    pub v: String,
    pub kid: String,
    pub cell: String,
    pub env: String,
    pub pin: String,
    pub purpose: String,
    pub sh: Hash,
    pub party: String,
    pub device: String,
    pub nonce: [u8; 32],
    pub time: String,
}

impl Sheet {
    /// The sealed members as CBOR.
    pub fn content(&self) -> Vec<u8> {
        let mut bytes = vec![0xa7];
        text(&mut bytes, "sh");
        blob(&mut bytes, self.sh.as_bytes());
        for (name, value) in [("pin", &self.pin), ("time", &self.time)] {
            text(&mut bytes, name);
            text(&mut bytes, value);
        }
        text(&mut bytes, "nonce");
        blob(&mut bytes, &self.nonce);
        for (name, value) in [
            ("party", &self.party),
            ("device", &self.device),
            ("purpose", &self.purpose),
        ] {
            text(&mut bytes, name);
            text(&mut bytes, value);
        }
        bytes
    }

    pub fn seal(&self, public: &[u8; 65]) -> Vec<u8> {
        self.seal_filled(public, &filled(&self.content()))
    }

    pub fn seal_filled(&self, public: &[u8; 65], filled: &[u8]) -> Vec<u8> {
        let mut bound = vec![0xa4];
        let readable = [
            ("v", &self.v),
            ("env", &self.env),
            ("kid", &self.kid),
            ("cell", &self.cell),
        ];
        for (name, value) in readable {
            text(&mut bound, name);
            text(&mut bound, value);
        }
        let (enc, ct) = DH_KEM_P256_HKDF_SHA256_AES_256
            .seal(
                b"wallet pin envelope 1",
                &bound,
                filled,
                &HpkePublicKey(public.to_vec()),
            )
            .unwrap();
        self.outer(&enc.0, &ct)
    }

    pub fn outer(&self, enc: &[u8], ct: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0xa6];
        text(&mut bytes, "v");
        text(&mut bytes, &self.v);
        text(&mut bytes, "ct");
        blob(&mut bytes, ct);
        text(&mut bytes, "enc");
        blob(&mut bytes, enc);
        for (name, value) in [("env", &self.env), ("kid", &self.kid), ("cell", &self.cell)] {
            text(&mut bytes, name);
            text(&mut bytes, value);
        }
        bytes
    }
}

/// Length, content, zeros up to 512 bytes.
pub fn filled(content: &[u8]) -> Vec<u8> {
    let mut bytes = u16::try_from(content.len()).unwrap().to_be_bytes().to_vec();
    bytes.extend_from_slice(content);
    bytes.resize(512, 0);
    bytes
}

fn head(bytes: &mut Vec<u8>, kind: u8, length: usize) {
    let kind = kind << 5;
    match length {
        0..=23 => bytes.push(kind | u8::try_from(length).unwrap()),
        24..=255 => bytes.extend([kind | 24, u8::try_from(length).unwrap()]),
        _ => {
            bytes.push(kind | 25);
            bytes.extend(u16::try_from(length).unwrap().to_be_bytes());
        }
    }
}

fn text(bytes: &mut Vec<u8>, text: &str) {
    head(bytes, 3, text.len());
    bytes.extend_from_slice(text.as_bytes());
}

fn blob(bytes: &mut Vec<u8>, blob: &[u8]) {
    head(bytes, 2, blob.len());
    bytes.extend_from_slice(blob);
}
