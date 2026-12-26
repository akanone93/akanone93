// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The hook of the owner of a kind: check, trial run, notice, and the switch of versions.

use std::sync::{Arc, Mutex};

use configuration::values::Unanswered;
use configuration::{
    ActivateRequest, Answer, ConfigApi, Configuration, Draft, Notice, Owner, ValidateRequest, Word,
    op,
};
use kit_contract::Code;
use kit_db::Cause;
use kit_ids::{ConfigVersionId, Instant};

use crate::release::{FUTURE, PAST, approve, put};
use crate::{World, admitted, serving};

/// A document that passes the schema; the owner of the test judges it.
const PRICE: &str =
    r#"{"code":"standard","version":1,"effectiveFrom":"2027-01-01T00:00:00.000Z","rules":[]}"#;

#[derive(Clone, Copy, PartialEq)]
enum Mood {
    Silent,
    OtherVersion,
    Refuses,
    NoTrial,
    Agrees(Notice),
}

struct Fees(Mutex<Mood>);

impl Fees {
    fn mood(&self) -> Mood {
        *self.0.lock().unwrap()
    }

    fn set(&self, mood: Mood) {
        *self.0.lock().unwrap() = mood;
    }
}

impl Owner for Fees {
    fn kinds(&self) -> &'static [&'static str] {
        &["fees"]
    }

    fn check<'a>(&'a self, draft: Draft<'a>) -> Answer<'a, Word> {
        let mood = self.mood();
        let word = Word {
            content_hash: if mood == Mood::OtherVersion {
                "0".repeat(64)
            } else {
                draft.content_hash.to_owned()
            },
            faults: (mood == Mood::Refuses)
                .then(|| Code::parse("rules").unwrap())
                .into_iter()
                .collect(),
            trial: if mood == Mood::NoTrial {
                Vec::new()
            } else {
                b"affected 3".to_vec()
            },
        };
        Box::pin(async move {
            if mood == Mood::Silent {
                Err(Unanswered)
            } else {
                Ok(word)
            }
        })
    }

    fn notice<'a>(&'a self, _: Draft<'a>, _: Instant, _: Instant) -> Answer<'a, Notice> {
        let mood = self.mood();
        Box::pin(async move {
            match mood {
                Mood::Agrees(notice) => Ok(notice),
                _ => Err(Unanswered),
            }
        })
    }
}

async fn validate(world: &mut World, module: &Configuration, release: ConfigVersionId) {
    let request = ValidateRequest {
        release_id: release,
    };
    let done: Result<_, crate::Failed> = world
        .ctx
        .transaction(Cause::operation("config.Validate"), async |tx| {
            let allowed = admitted::<op::Validate>();
            let answer = module.validate(tx, &allowed, request.clone());
            answer.await.map_err(crate::Failed::Refused)
        })
        .await;
    done.unwrap();
}

async fn schedule(
    world: &mut World,
    module: &Configuration,
    release: ConfigVersionId,
    at: &str,
) -> bool {
    let etag = world
        .db
        .ask("SELECT 'v' || etag FROM config.release WHERE title = 'price'");
    let request = ActivateRequest {
        release_id: release,
        etag: kit_contract::Token::parse(&etag).unwrap(),
        effective_at: kit_ids::Instant::parse(at).unwrap(),
    };
    let allowed = admitted::<op::Activate>();
    module
        .activate(&mut world.ctx, &allowed, request)
        .await
        .is_ok()
}

fn state(world: &World) -> String {
    world
        .db
        .ask("SELECT state FROM config.release WHERE title = 'price'")
}

fn told(world: &World) -> String {
    world
        .db
        .ask("SELECT count(*) FROM config.kit_outbox WHERE kind = 'config.priceChangeScheduled.v1'")
}

// Verifies: CFG-031, PRL-050, PRL-051, PRL-052.
#[tokio::test(flavor = "multi_thread")]
async fn without_the_owners_word_a_price_version_neither_passes_nor_starts() {
    let (mut world, _, module) = serving().await;
    let owner = Arc::new(Fees(Mutex::new(Mood::Silent)));
    let module = module.with_owner(owner.clone());
    let release = put(&mut world, &module, "price", "fees", "standard", PRICE).await;
    for mood in [
        Mood::Silent,
        Mood::OtherVersion,
        Mood::Refuses,
        Mood::NoTrial,
    ] {
        owner.set(mood);
        validate(&mut world, &module, release).await;
        assert_eq!(state(&world), "draft");
    }
    owner.set(Mood::Agrees(Notice::TooShort));
    validate(&mut world, &module, release).await;
    assert_eq!(state(&world), "checked");
    approve(&world, "price");

    assert!(!schedule(&mut world, &module, release, PAST).await);
    owner.set(Mood::Silent);
    assert!(!schedule(&mut world, &module, release, FUTURE).await);
    assert_eq!(
        (state(&world).as_str(), told(&world).as_str()),
        ("approved", "0")
    );

    owner.set(Mood::Agrees(Notice::Due));
    assert!(schedule(&mut world, &module, release, FUTURE).await);
    assert_eq!(
        (state(&world).as_str(), told(&world).as_str()),
        ("scheduled", "1")
    );
    // Too early: nothing switches, and a second schedule tells nobody again.
    assert_eq!(module.activate_due(&mut world.ctx).await.unwrap(), 0);
    assert!(!schedule(&mut world, &module, release, FUTURE).await);
    assert_eq!(told(&world), "1");
}

// Verifies: PRL-051, CFG-010.
#[tokio::test(flavor = "multi_thread")]
async fn a_price_version_switches_once_at_its_time() {
    let (mut world, reader, module) = serving().await;
    let owner = Arc::new(Fees(Mutex::new(Mood::Agrees(Notice::None))));
    let module = module.with_owner(owner);
    let release = put(&mut world, &module, "price", "fees", "standard", PRICE).await;
    validate(&mut world, &module, release).await;
    approve(&world, "price");
    assert!(schedule(&mut world, &module, release, PAST).await);
    assert_eq!(told(&world), "0");
    let key = ("fees".to_owned(), "standard".to_owned());
    assert!(!reader.snapshot().documents.contains_key(&key));
    assert_eq!(module.activate_due(&mut world.ctx).await.unwrap(), 1);
    assert_eq!(module.activate_due(&mut world.ctx).await.unwrap(), 0);
    assert!(reader.refresh(&mut world.ctx).await.unwrap());
    assert!(reader.snapshot().documents.contains_key(&key));
}
