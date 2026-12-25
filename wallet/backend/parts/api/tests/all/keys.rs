// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use std::sync::atomic::Ordering;

use api::{
    DocumentFault, KeyDocument, KeyService, PublicEntry, Purpose, Reader, TrustedRoot, TurnFault,
};
use gateway_sim::{NOW, Root, at};
use proofs::Env;

use crate::stage::{READS, Stage};

const HOUR: i64 = 3_600_000;

// Verifies: PLT-072.
// Example: PLT-072/a.
#[tokio::test(start_paused = true)]
async fn a_channel_key_changes_every_day_opens_two_and_is_then_destroyed() {
    let stage = Stage::new();
    let service = &stage.bank.service;
    let first = service.stored()[0].clone();
    let (recorded, _) = stage.call(&stage.bank.make(READS, 1));
    stage
        .api
        .turn_keys(service.as_ref(), at(NOW + 23 * HOUR))
        .unwrap();
    assert_eq!(service.stored().len(), 1);
    stage
        .api
        .turn_keys(service.as_ref(), at(NOW + 24 * HOUR))
        .unwrap();
    assert_eq!(service.stored().len(), 2);
    let next = stage.bank.document(&stage.api, &[], NOW + 24 * HOUR);
    assert_ne!(next.keys[0].public, stage.document.keys[0].public);
    // A pass lives a minute, so the old key is shown to open with a call made now to it.
    let send = |now: i64, nonce| {
        let mut make = stage.bank.make(READS, nonce);
        make.made = now;
        gateway_sim::seal(
            &stage.document.keys[0].public,
            &stage.bank.cell.to_string(),
            &stage.bank.inner(&make),
        )
        .0
    };
    let late = NOW + 48 * HOUR - 1;
    stage.through(&send(late, 2), "AL2", late).await.unwrap();
    let ended = NOW + 48 * HOUR;
    assert!(stage.through(&send(ended, 3), "AL2", ended).await.is_err());
    stage.api.turn_keys(service.as_ref(), at(ended)).unwrap();
    assert!(!service.stored().contains(&first), "destroyed in the store");
    assert!(stage.through(&recorded, "AL2", ended).await.is_err());
}

// Verifies: PLT-072.
#[tokio::test(start_paused = true)]
async fn a_key_that_the_store_keeps_is_gone_from_memory_and_told() {
    let stage = Stage::new();
    let service = &stage.bank.service;
    service.keeps_all.store(true, Ordering::SeqCst);
    let later = NOW + 49 * HOUR;
    let turned = stage.api.turn_keys(service.as_ref(), at(later));
    assert_eq!(turned, Err(TurnFault::NotDestroyed));
    let mut make = stage.bank.make(READS, 1);
    make.made = later;
    let (body, _) = stage.call_to_first(&make);
    assert!(stage.through(&body, "AL2", later).await.is_err());
}

impl Stage {
    fn call_to_first(&self, make: &gateway_sim::Make) -> (Vec<u8>, api::sealed::AnswerKey) {
        gateway_sim::seal(
            &self.document.keys[0].public,
            &self.bank.cell.to_string(),
            &self.bank.inner(make),
        )
    }
}

fn pin(end: i64) -> PublicEntry {
    PublicEntry {
        purpose: Purpose::PinEnvelope,
        id: "pin-1".to_owned(),
        public: vec![4; 65],
        end,
    }
}

fn trusted(root: &Root) -> TrustedRoot {
    TrustedRoot {
        name: root.name.clone(),
        public: root.public(),
    }
}

// Verifies: PLT-083, PLT-081.
#[tokio::test(start_paused = true)]
async fn an_altered_document_and_one_signed_by_the_platform_are_refused() {
    let stage = Stage::new();
    let first = Root::new("root-1");
    let roots = [trusted(&first), trusted(&Root::new("root-2"))];
    let cell = stage.bank.cell.to_string();
    let reader = Reader {
        roots: &roots,
        cell: &cell,
        env: Env::Test,
        last: 0,
    };
    let newer = stage.bank.document(&stage.api, &[], NOW);
    let signed = newer.sign(&first).unwrap();
    assert!(reader.read(&signed).is_ok());
    let mut altered = signed.clone();
    altered.insert(signed.find('.').unwrap() + 3, 'A');
    assert!(reader.read(&altered).is_err());
    // The key of the platform signs no document.
    let claims = stage
        .platform
        .claims("AL2", gateway_sim::suite::request(b""), at(NOW));
    assert!(reader.read(&stage.platform.sign(&claims)).is_err());
}

// Verifies: PLT-072, PLT-083, PLT-081, SCR-036.
// Example: PLT-083/a.
#[tokio::test(start_paused = true)]
async fn a_key_document_is_refused_without_a_root_a_higher_number_and_known_methods() {
    let stage = Stage::new();
    let (first, second, other) = (
        Root::new("root-1"),
        Root::new("root-2"),
        Root::new("root-1"),
    );
    let roots = [trusted(&first), trusted(&second)];
    let cell = stage.bank.cell.to_string();
    let reader = |last| Reader {
        roots: &roots,
        cell: &cell,
        env: Env::Test,
        last,
    };
    let older = stage.bank.document(&stage.api, &[pin(NOW + HOUR)], NOW);
    let newer = stage.bank.document(&stage.api, &[pin(NOW + HOUR)], NOW);
    assert!(newer.number > older.number);
    for root in [&first, &second] {
        let signed = newer.sign(root).unwrap();
        assert_eq!(reader(older.number).read(&signed), Ok(newer.clone()));
        assert_eq!(reader(newer.number).read(&signed), Ok(newer.clone()));
    }
    let read = |document: &KeyDocument, root: &Root| {
        reader(newer.number).read(&document.sign(root).unwrap())
    };
    assert_eq!(read(&older, &first), Err(DocumentFault::Older));
    assert_eq!(read(&newer, &other), Err(DocumentFault::Signature));
    assert_eq!(
        read(&newer, &Root::new("root-3")),
        Err(DocumentFault::Signature)
    );
    let changes: [fn(&mut KeyDocument); 5] = [
        |d| d.versions = vec!["0".to_owned()],
        |d| d.versions.push("2".to_owned()),
        |d| d.methods = vec!["hpke-p256-hkdfsha256-aes128gcm".to_owned()],
        |d| d.methods.push("none".to_owned()),
        |d| d.env = Env::Live,
    ];
    let expected = [DocumentFault::Weaker; 4]
        .into_iter()
        .chain([DocumentFault::Cell]);
    for (change, fault) in changes.into_iter().zip(expected) {
        let mut changed = newer.clone();
        change(&mut changed);
        assert_eq!(read(&changed, &first), Err(fault));
    }
    assert!(newer.key(Purpose::PinEnvelope, at(NOW)).is_some());
    assert!(newer.key(Purpose::PinEnvelope, at(NOW + HOUR)).is_none());
    assert!(newer.key(Purpose::Releases, at(NOW)).is_none());
    assert_eq!(
        newer.key(Purpose::Channel, at(NOW)).unwrap().end,
        NOW + 24 * HOUR
    );
    assert!(stage.bank.service.next_number() > Some(newer.number));
}

// Verifies: PLT-072.
#[tokio::test(start_paused = true)]
async fn an_instance_whose_clock_is_behind_destroys_no_new_key() {
    let stage = Stage::new();
    let service = &stage.bank.service;
    let stored = service.stored();
    for behind in [1000, 2 * HOUR] {
        let turned = stage.api.turn_keys(service.as_ref(), at(NOW - behind));
        assert_eq!(turned, Ok(()), "{behind}");
        assert!(service.stored().contains(&stored[0]), "{behind}");
    }
}
