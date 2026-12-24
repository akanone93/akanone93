// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

#![allow(clippy::indexing_slicing)]

use proofs::{CellId, Env, Hash, Instant, Word};
use rustls::crypto::hpke::Hpke as _;

use super::{Closed, EnvelopeKey, Opened, Place, open};
use crate::test_keys::{ENVELOPE_KEY, TestKeys};
use crate::test_seal::{Sheet, filled};

const CELL: &str = "cel_01jv0000000000000000000000";
const NOW: &str = "2026-12-22T09:15:04.120Z";

fn w<W: Word>(text: &str) -> W {
    W::read(text).unwrap()
}

fn sheet() -> Sheet {
    Sheet {
        v: "1".into(),
        kid: ENVELOPE_KEY.into(),
        cell: CELL.into(),
        env: "test".into(),
        pin: "738291".into(),
        purpose: "approve".into(),
        sh: Hash::of(b"signed bytes"),
        party: "pty_01jv0000000000000000000000".into(),
        device: "the thumbprint".into(),
        nonce: [5; 32],
        time: NOW.into(),
    }
}

async fn open_at(keys: &TestKeys, envelope: &[u8], now: &str) -> Result<Opened, Closed> {
    let known = [EnvelopeKey {
        kid: w(ENVELOPE_KEY),
        public: keys.0.envelope_public,
        document: b"document".to_vec(),
        from: w("2026-01-01T00:00:00.000Z"),
        until: w("2027-01-01T00:00:00.000Z"),
    }];
    let place = Place {
        cell: &w::<CellId>(CELL),
        env: Env::Test,
        keys: &known,
        now: w::<Instant>(now),
    };
    open(envelope, &place, keys).await
}

async fn refused(keys: &TestKeys, envelope: &[u8]) -> Option<Closed> {
    open_at(keys, envelope, NOW).await.err()
}

// Verifies: IDN-002, IDN-003.
#[tokio::test]
async fn an_envelope_of_another_implementation_is_opened() {
    let keys = TestKeys::new();
    let sheet = sheet();
    let envelope = sheet.seal(&keys.0.envelope_public);
    let opened = open_at(&keys, &envelope, NOW).await.ok().unwrap();
    assert_eq!(opened.pin.digits(), b"738291");
    assert_eq!(opened.purpose.write(), "approve");
    assert_eq!(opened.signed_hash, sheet.sh);
    assert_eq!(opened.party.unwrap().write(), sheet.party);
    assert_eq!(opened.device.as_str(), sheet.device);
    assert_eq!(opened.number, sheet.nonce);
    assert_eq!(opened.time.write(), NOW);
}

// Verifies: IDN-002.
#[tokio::test]
async fn the_size_says_nothing_about_the_pin() {
    let keys = TestKeys::new();
    let short = Sheet {
        pin: "0000".into(),
        party: String::new(),
        ..sheet()
    };
    let envelope = short.seal(&keys.0.envelope_public);
    assert_eq!(envelope.len(), sheet().seal(&keys.0.envelope_public).len());
    let opened = open_at(&keys, &envelope, NOW).await.ok().unwrap();
    assert!(opened.party.is_none());
}

// Verifies: IDN-003.
#[tokio::test]
async fn one_changed_byte_closes_it() {
    let keys = TestKeys::new();
    let envelope = sheet().seal(&keys.0.envelope_public);
    for place in 0..envelope.len() {
        let mut changed = envelope.clone();
        changed[place] ^= 1;
        assert_eq!(refused(&keys, &changed).await, Some(Closed::Invalid));
    }
    assert_eq!(refused(&keys, &envelope[1..]).await, Some(Closed::Invalid));
    assert_eq!(refused(&keys, &[0; 4096]).await, Some(Closed::Invalid));
}

// Verifies: IDN-003.
#[tokio::test]
async fn it_must_be_made_for_this_cell_environment_and_key() {
    let keys = TestKeys::new();
    let public = keys.0.envelope_public;
    let others = [
        Sheet {
            cell: "cel_01jv0000000000000000000001".into(),
            ..sheet()
        },
        Sheet {
            env: "live".into(),
            ..sheet()
        },
        Sheet {
            kid: "pin-envelope-0".into(),
            ..sheet()
        },
        Sheet {
            v: "2".into(),
            ..sheet()
        },
    ];
    for other in others {
        assert_eq!(
            refused(&keys, &other.seal(&public)).await,
            Some(Closed::Invalid)
        );
    }
    let envelope = sheet().seal(&public);
    for wrong_time in ["2025-12-31T23:59:59.999Z", "2027-01-01T00:00:00.000Z"] {
        let opened = open_at(&keys, &envelope, wrong_time).await;
        assert_eq!(opened.err(), Some(Closed::Invalid));
    }
    assert_eq!(keys.0.agreed.count(), 0, "no key was used for them");
}

// Verifies: IDN-003.
#[tokio::test]
async fn sealed_members_of_another_form_are_refused() {
    let keys = TestKeys::new();
    let public = keys.0.envelope_public;
    let wrong = [
        Sheet {
            pin: "12345a".into(),
            ..sheet()
        },
        Sheet {
            pin: "123".into(),
            ..sheet()
        },
        Sheet {
            purpose: "other".into(),
            ..sheet()
        },
        Sheet {
            party: "pty_1".into(),
            ..sheet()
        },
        Sheet {
            device: String::new(),
            ..sheet()
        },
        Sheet {
            time: "2026-12-22T09:15:04Z".into(),
            ..sheet()
        },
    ];
    for sheet in wrong {
        assert_eq!(
            refused(&keys, &sheet.seal(&public)).await,
            Some(Closed::Invalid)
        );
    }
    let mut noisy = filled(&sheet().content());
    *noisy.last_mut().unwrap() = 1;
    let envelope = sheet().seal_filled(&public, &noisy);
    assert_eq!(refused(&keys, &envelope).await, Some(Closed::Invalid));
    let mut long = filled(&sheet().content());
    long[0] = 0xff;
    let envelope = sheet().seal_filled(&public, &long);
    assert_eq!(refused(&keys, &envelope).await, Some(Closed::Invalid));
}

// Verifies: IDN-010.
#[tokio::test]
async fn a_silent_key_service_is_no_fault_of_the_envelope() {
    let keys = TestKeys::new();
    let envelope = sheet().seal(&keys.0.envelope_public);
    keys.0.agreed.stop();
    assert_eq!(refused(&keys, &envelope).await, Some(Closed::NotAvailable));
    keys.0.agreed.start();
    assert_eq!(refused(&keys, &envelope).await, None);
    let other = rustls::crypto::aws_lc_rs::hpke::DH_KEM_P256_HKDF_SHA256_AES_256
        .generate_key_pair()
        .unwrap()
        .0;
    let foreign = sheet().seal(&other.0.try_into().unwrap());
    assert_eq!(refused(&keys, &foreign).await, Some(Closed::Invalid));
}
