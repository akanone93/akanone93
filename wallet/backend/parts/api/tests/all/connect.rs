// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use api::connect::{LONGEST_LIFE, Line, LineFault, client, server};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use rustls::{ClientConnection, ProtocolVersion, ServerConnection, Stream};

const PLATFORM: &str = "spiffe://platform.test/gateway";
const CELL: &str = "spiffe://cell.test/api";
const SIGNED_WITH: &[u8] = &[0x30, 10, 6, 8, 0x2a, 0x86, 0x48, 0xce, 0x3d, 4, 3, 2];
const HOUR: i64 = 3600;

/// One value of DER with its tag.
fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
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
    sequence(&[&der(
        0x31,
        &[&sequence(&[&oid, &der(0x0c, &[common.as_bytes()])])],
    )])
}

struct Authority {
    key: EcdsaKeyPair,
    certificate: CertificateDer<'static>,
}

fn pair() -> (EcdsaKeyPair, Vec<u8>) {
    let random = SystemRandom::new();
    let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random).unwrap();
    let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, document.as_ref());
    (key.unwrap(), document.as_ref().to_vec())
}

/// A certificate, signed by `signer`, valid from and to these seconds relative to now.
fn certificate(
    signer: &EcdsaKeyPair,
    public: &[u8],
    uri: Option<&str>,
    life: (i64, i64),
) -> CertificateDer<'static> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let algorithm = [
        &[6, 7, 0x2a, 0x86, 0x48, 0xce, 0x3d, 2, 1][..],
        &[6, 8, 0x2a, 0x86, 0x48, 0xce, 0x3d, 3, 1, 7],
    ]
    .concat();
    let spki = sequence(&[&sequence(&[&algorithm]), &der(3, &[&[0], public])]);
    let extension = match uri {
        Some(uri) => {
            let names = sequence(&[&der(0x86, &[uri.as_bytes()])]);
            sequence(&[&[6, 3, 0x55, 0x1d, 0x11], &der(4, &[&names])])
        }
        None => {
            let ca = sequence(&[&[1, 1, 0xff]]);
            sequence(&[&[6, 3, 0x55, 0x1d, 0x13], &[1, 1, 0xff], &der(4, &[&ca])])
        }
    };
    let subject = if uri.is_some() { "end" } else { "authority" };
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
    CertificateDer::from(sequence(&[&tbs, SIGNED_WITH, &signed]))
}

impl Authority {
    fn new() -> Self {
        let (key, _) = pair();
        let public = key.public_key().as_ref().to_vec();
        let certificate = certificate(&key, &public, None, (-HOUR, 1000 * HOUR));
        Self { key, certificate }
    }

    fn issue(
        &self,
        uri: &str,
        life: (i64, i64),
    ) -> (CertificateDer<'static>, PrivateKeyDer<'static>) {
        let (key, document) = pair();
        let public = key.public_key().as_ref().to_vec();
        let certificate = certificate(&self.key, &public, Some(uri), life);
        (certificate, PrivatePkcs8KeyDer::from(document).into())
    }
}

fn line(peer: &str, authority: &Authority) -> Line {
    Line {
        peer: peer.to_owned(),
        authority: authority.certificate.clone(),
        longest_life: LONGEST_LIFE,
    }
}

/// What one side presents.
#[derive(Clone, Copy)]
struct Side<'a> {
    name: &'a str,
    life: (i64, i64),
}

const SERVER: Side<'static> = Side {
    name: CELL,
    life: (-HOUR, 23 * HOUR),
};
const CALLER: Side<'static> = Side {
    name: PLATFORM,
    life: (-HOUR, 23 * HOUR),
};

/// A real connection on this machine: whether both sides got what the other sent.
fn connect(cell: Side<'_>, platform: Side<'_>, foreign: bool) -> bool {
    let (cells, platforms, other) = (Authority::new(), Authority::new(), Authority::new());
    let (chain, key) = cells.issue(cell.name, cell.life);
    let accepting = server(&line(PLATFORM, &platforms), vec![chain], key).unwrap();
    let issuer = if foreign { &other } else { &platforms };
    let (chain, key) = issuer.issue(platform.name, platform.life);
    let calling = client(&line(CELL, &cells), vec![chain], key).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let patience = Some(Duration::from_secs(5));
    std::thread::scope(|scope| {
        let served = scope.spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(patience).unwrap();
            let mut state = ServerConnection::new(Arc::new(accepting)).unwrap();
            let mut stream = Stream::new(&mut state, &mut socket);
            let mut asked = [0; 4];
            stream.read_exact(&mut asked).is_ok()
                && stream.write_all(b"pong").is_ok()
                && state.protocol_version() == Some(ProtocolVersion::TLSv1_3)
        });
        let mut socket = TcpStream::connect(address).unwrap();
        socket.set_read_timeout(patience).unwrap();
        let name = ServerName::try_from("cell.test").unwrap();
        let mut state = ClientConnection::new(Arc::new(calling), name).unwrap();
        let mut stream = Stream::new(&mut state, &mut socket);
        let mut answer = [0; 4];
        let got = stream.write_all(b"ping").is_ok() && stream.read_exact(&mut answer).is_ok();
        drop(socket);
        served.join().unwrap() && got
    })
}

// Verifies: PLT-080.
#[test]
fn both_sides_connect_only_with_the_registered_name_and_a_short_certificate() {
    assert!(connect(SERVER, CALLER, false));
    let exactly = (-HOUR, 23 * HOUR);
    assert!(connect(
        Side {
            life: exactly,
            ..SERVER
        },
        CALLER,
        false
    ));
    for life in [
        (-HOUR, 23 * HOUR + 1),
        (-2 * HOUR, -HOUR),
        (HOUR, 2 * HOUR),
        (-30 * HOUR, HOUR),
    ] {
        assert!(
            !connect(Side { life, ..SERVER }, CALLER, false),
            "server {life:?}"
        );
        assert!(
            !connect(SERVER, Side { life, ..CALLER }, false),
            "caller {life:?}"
        );
    }
    for name in ["spiffe://cell.test/engine", "spiffe://cell.test/api/x"] {
        assert!(!connect(Side { name, ..SERVER }, CALLER, false), "{name}");
        assert!(!connect(SERVER, Side { name, ..CALLER }, false), "{name}");
    }
    assert!(!connect(SERVER, CALLER, true), "another authority");
}

// Verifies: PLT-080.
#[test]
fn a_rule_without_a_name_or_with_a_longer_life_is_refused() {
    let authority = Authority::new();
    let issue = || authority.issue(CELL, (-HOUR, HOUR));
    let mut long = line(PLATFORM, &authority);
    long.longest_life = LONGEST_LIFE + Duration::from_secs(1);
    for rule in [long, line("", &authority)] {
        let (chain, key) = issue();
        let found = server(&rule, vec![chain], key).map(drop);
        assert_eq!(found, Err(LineFault::Rule));
        let (chain, key) = issue();
        let found = client(&rule, vec![chain], key).map(drop);
        assert_eq!(found, Err(LineFault::Rule));
    }
}
