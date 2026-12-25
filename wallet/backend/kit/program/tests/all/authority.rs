// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A certificate authority of a test cell: certificates as DER by hand, no library for it.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair as _};
use kit_ids::{Clock as _, SystemClock};

const SIGNED_WITH: &[u8] = &[0x30, 10, 6, 8, 0x2a, 0x86, 0x48, 0xce, 0x3d, 4, 3, 2];
pub const HOUR: i64 = 3600;
/// From a minute ago to fifty minutes ahead.
pub const NOW: (i64, i64) = (-60, 3000);

pub fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let body = parts.concat();
    let length = body.len().to_be_bytes();
    let length: Vec<u8> = length.into_iter().skip_while(|b| *b == 0).collect();
    let mut out = vec![tag];
    if body.len() < 128 {
        out.push(body.len() as u8);
    } else {
        out.push(0x80 | length.len() as u8);
        out.extend(length);
    }
    out.extend(body);
    out
}

fn sequence(parts: &[&[u8]]) -> Vec<u8> {
    der(0x30, parts)
}

/// `YYMMDDHHMMSSZ` of seconds since 1970.
fn utc(seconds: i64) -> Vec<u8> {
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let text = format!(
        "{:02}{month:02}{day:02}{:02}{:02}{:02}Z",
        year % 100,
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    );
    der(0x17, &[text.as_bytes()])
}

fn name(common: &str) -> Vec<u8> {
    let oid = [6, 3, 0x55, 4, 3];
    let value = sequence(&[&oid, &der(0x0c, &[common.as_bytes()])]);
    sequence(&[&der(0x31, &[&value])])
}

fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let word = (0..3).fold(0_u32, |w, i| {
            w << 8 | u32::from(*chunk.get(i).unwrap_or(&0))
        });
        for i in 0..4 {
            let sign = SIGNS[(word >> (18 - 6 * i)) as usize & 63] as char;
            out.push(if i <= chunk.len() { sign } else { '=' });
        }
    }
    out
}

fn pem(label: &str, bytes: &[u8]) -> String {
    let text = base64(bytes);
    let lines: Vec<&str> = text
        .as_bytes()
        .chunks(64)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect();
    format!(
        "-----BEGIN {label}-----\n{}\n-----END {label}-----\n",
        lines.join("\n")
    )
}

fn pair() -> (EcdsaKeyPair, Vec<u8>) {
    let random = SystemRandom::new();
    let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random).unwrap();
    let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, document.as_ref());
    (key.unwrap(), document.as_ref().to_vec())
}

fn certificate(signer: &EcdsaKeyPair, public: &[u8], uris: &[&str], life: (i64, i64)) -> Vec<u8> {
    let now = SystemClock.now().unix_millis() / 1000;
    let algorithm = [
        &[6, 7, 0x2a, 0x86, 0x48, 0xce, 0x3d, 2, 1][..],
        &[6, 8, 0x2a, 0x86, 0x48, 0xce, 0x3d, 3, 1, 7],
    ]
    .concat();
    let spki = sequence(&[&sequence(&[&algorithm]), &der(3, &[&[0], public])]);
    let extension = if uris.is_empty() {
        let ca = sequence(&[&[1, 1, 0xff]]);
        sequence(&[&[6, 3, 0x55, 0x1d, 0x13], &[1, 1, 0xff], &der(4, &[&ca])])
    } else {
        let names: Vec<u8> = uris
            .iter()
            .flat_map(|u| der(0x86, &[u.as_bytes()]))
            .collect();
        sequence(&[&[6, 3, 0x55, 0x1d, 0x11], &der(4, &[&sequence(&[&names])])])
    };
    let subject = if uris.is_empty() { "authority" } else { "end" };
    let tbs = sequence(&[
        &der(0xa0, &[&[2, 1, 2]]),
        &[2, 1, 1],
        SIGNED_WITH,
        &name("authority"),
        &sequence(&[&utc(now + life.0), &utc(now + life.1)]),
        &name(subject),
        &spki,
        &der(0xa3, &[&sequence(&[&extension])]),
    ]);
    let signature = signer.sign(&SystemRandom::new(), &tbs).unwrap();
    let signed = der(3, &[&[0], signature.as_ref()]);
    sequence(&[&tbs, SIGNED_WITH, &signed])
}

pub struct Issued {
    pub der: Vec<u8>,
    pub pem: String,
}

pub struct Authority {
    key: EcdsaKeyPair,
    pub pem: String,
    pub der: Vec<u8>,
}

impl Authority {
    pub fn new() -> Self {
        let (key, _) = pair();
        let public = key.public_key().as_ref().to_vec();
        let der = certificate(&key, &public, &[], (-HOUR, 1000 * HOUR));
        let pem = pem("CERTIFICATE", &der);
        Self { key, pem, der }
    }

    pub fn issue(&self, uris: &[&str], life: (i64, i64)) -> Issued {
        let (key, document) = pair();
        let public = key.public_key().as_ref().to_vec();
        let der = certificate(&self.key, &public, uris, life);
        let pem = pem("CERTIFICATE", &der) + &pem("PRIVATE KEY", &document);
        Issued { der, pem }
    }

    /// Writes the folder of the certificates of one program.
    pub fn folder(&self, at: &Path, identity: &Issued) -> PathBuf {
        std::fs::create_dir_all(at).unwrap();
        std::fs::write(at.join("authority.pem"), &self.pem).unwrap();
        std::fs::write(at.join("withdrawn"), "").unwrap();
        exchange(at, identity);
        at.to_owned()
    }
}

/// Puts a new certificate in place in one step.
pub fn exchange(folder: &Path, identity: &Issued) {
    std::fs::write(folder.join("next.pem"), &identity.pem).unwrap();
    std::fs::rename(folder.join("next.pem"), folder.join("identity.pem")).unwrap();
}

pub fn withdraw(folder: &Path, identity: &Issued) {
    let hash = digest(&SHA256, &identity.der);
    let hex: String = hash.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    std::fs::write(folder.join("withdrawn"), hex).unwrap();
}
