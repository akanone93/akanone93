// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The hook of the owner of a kind: check, trial run, notice, and the switch of versions.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use configuration::values::Unanswered;
use configuration::{
    ActivateRequest, Answer, ConfigApi, Configuration, Draft, Notice, Owner, ValidateRequest, Word,
    op,
};
use kit_contract::{Code, PersonalText};
use kit_db::Cause;
use kit_ids::{ConfigVersionId, Instant};

use crate::release::{FUTURE, PAST, approve, put};
use crate::{World, admitted, draft, serving};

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
        &["fees", "limits"]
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
    schedule_titled(world, module, release, "price", at).await
}

async fn schedule_titled(
    world: &mut World,
    module: &Configuration,
    release: ConfigVersionId,
    title: &str,
    at: &str,
) -> bool {
    let question = format!("SELECT 'v' || etag FROM config.release WHERE title = '{title}'");
    let etag = world.db.ask(&question);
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

// Verifies: CFG-001, CFG-040.
#[tokio::test(flavor = "multi_thread")]
async fn a_release_that_a_module_cannot_use_neither_passes_nor_starts() {
    let (mut world, reader, module) = serving().await;
    let owner = Arc::new(Fees(Mutex::new(Mood::Agrees(Notice::None))));
    let module = module.with_owner(owner).tried_by(|all| {
        let fees = all.keys().any(|(kind, _)| kind == "fees");
        if fees { vec!["fees"] } else { Vec::new() }
    });
    let release = put(&mut world, &module, "price", "fees", "standard", PRICE).await;
    validate(&mut world, &module, release).await;
    assert_eq!(state(&world), "draft");

    // The same release, passed before the module could no longer use it.
    let module = module.tried_by(|_| Vec::new());
    validate(&mut world, &module, release).await;
    approve(&world, "price");
    assert!(schedule(&mut world, &module, release, PAST).await);
    let module = module.tried_by(|_| vec!["fees"]);
    assert_eq!(module.activate_due(&mut world.ctx).await.unwrap(), 0);
    reader.refresh(&mut world.ctx).await.unwrap();
    let key = ("fees".to_owned(), "standard".to_owned());
    assert!(!reader.snapshot().documents.contains_key(&key));
}

mod real {
    //! The owner of `pricing-limits` itself, with surroundings of the test.

    use std::collections::BTreeSet;

    use configuration::Prices;
    use kit_ids::FixedClock;
    use kit_money::{Currency, Money};
    use pricing_limits::{
        Allowed, Calendar, Code as Name, Documents, Facts, History, LocalZone, Packs, PastMovement,
        PlaceRules, Places, PriceOwner, Surroundings,
    };

    use super::*;

    struct Around;

    fn name(text: &str) -> Name {
        Name::parse(text).unwrap()
    }

    fn zone() -> LocalZone {
        LocalZone::named("Etc/UTC").unwrap()
    }

    impl Surroundings for Around {
        fn allowed(&self, _: &Documents) -> Option<Vec<Allowed>> {
            let of = |text: &str| BTreeSet::from([name(text)]);
            Some(vec![Allowed {
                movement_type: name("p2p_transfer"),
                currency: Currency::parse("XOF").ok()?,
                received_currency: Currency::parse("KWD").ok(),
                channels: of("app"),
                roles: of("customer"),
                levels: of("level1"),
                amounts: (1, 1_000_000),
            }])
        }

        fn packs(&self, _: &Documents) -> Option<Packs> {
            let home = PlaceRules {
                zone: zone(),
                taxes: Vec::new(),
                limits: Vec::new(),
                fees_max: Vec::new(),
                fees_not_above: Vec::new(),
                increase_notice_days: 30,
                raise_delay_hours: 24,
            };
            Packs::new(name("XT"), [(name("XT"), home)].into()).ok()
        }

        fn calendar(&self, _: &Documents) -> Option<Calendar> {
            Calendar::new(zone(), 1).ok()
        }

        fn history(&self) -> Option<History> {
            let currency = Currency::parse("XOF").ok()?;
            Some(History {
                reference: vec![PastMovement {
                    amount: Money::new(currency, 1_000).require_positive().ok()?,
                    charges: Money::new(currency, 0),
                    received: Currency::parse("KWD").ok(),
                    facts: Facts::default(),
                    places: Places::default(),
                    limit: None,
                }],
                ..History::default()
            })
        }
    }

    fn margin(version: u32, margin: u32) -> String {
        format!(
            r#"{{"code":"standard","version":{version},"effectiveFrom":"2027-01-01T00:00:00.000Z","rules":[{{"code":"a","from":"XOF","to":"KWD","when":[],"margin":{margin}}}]}}"#
        )
    }

    // Verifies: CFG-031, PRL-050, PRL-051, PRL-052.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_price_goes_from_draft_to_active_and_a_rise_waits_for_its_notice() {
        let (mut world, reader, module) = serving().await;
        let clock = Arc::new(FixedClock::new(
            Instant::parse("2027-01-10T12:00:00.000Z").unwrap(),
        ));
        let owner = PriceOwner::new(Arc::new(Around), clock);
        let module = module.with_owner(Arc::new(Prices(Arc::new(owner))));
        let first = put(
            &mut world,
            &module,
            "price",
            "rates",
            "standard",
            &margin(1, 10),
        )
        .await;
        validate(&mut world, &module, first).await;
        assert_eq!(state(&world), "checked");
        approve(&world, "price");
        assert!(schedule(&mut world, &module, first, PAST).await);
        assert_eq!(module.activate_due(&mut world.ctx).await.unwrap(), 1);
        assert!(reader.refresh(&mut world.ctx).await.unwrap());
        let key = ("rates".to_owned(), "standard".to_owned());
        assert!(reader.snapshot().documents.contains_key(&key));
        // The rise is built on the version that is active.
        let seen = world.db.ask(
            "SELECT replace(id::text, '-', '') FROM config.document_version WHERE kind = 'rates'",
        );
        let seen = u128::from_str_radix(&seen, 16).unwrap().to_be_bytes();
        let mut request = draft("rates", "standard", &margin(2, 20));
        request.title = Some(kit_contract::PersonalText::new("rise".to_owned()));
        request.base_version = Some(ConfigVersionId::from_bytes(seen).unwrap());
        let rise = world.put(&module, request).await.unwrap().release.id;
        validate(&mut world, &module, rise).await;
        assert_eq!(of_rise(&world, "state"), "checked");
        approve(&world, "rise");
        assert!(!start(&mut world, &module, rise, PAST).await);
        assert_eq!(told(&world), "0");
        assert!(start(&mut world, &module, rise, FUTURE).await);
        assert_eq!(
            (of_rise(&world, "state").as_str(), told(&world).as_str()),
            ("scheduled", "1")
        );
    }

    fn of_rise(world: &World, column: &str) -> String {
        let query = format!("SELECT {column} FROM config.release WHERE title = 'rise'");
        world.db.ask(&query)
    }

    async fn start(
        world: &mut World,
        module: &Configuration,
        release: ConfigVersionId,
        at: &str,
    ) -> bool {
        let etag = of_rise(world, "'v' || etag");
        let request = ActivateRequest {
            release_id: release,
            etag: kit_contract::Token::parse(&etag).unwrap(),
            effective_at: kit_ids::Instant::parse(at).unwrap(),
        };
        let allowed = admitted::<op::Activate>();
        let done = module.activate(&mut world.ctx, &allowed, request).await;
        done.is_ok()
    }
}

/// A fee, a limit, a biller and a brand as documents; `n` changes a value of each.
fn added(n: u32) -> [(&'static str, &'static str, String); 4] {
    let from = "2027-01-01T00:00:00.000Z";
    let fee = format!(
        r#"{{"code":"added","version":{n},"effectiveFrom":"{from}","rules":[{{"code":"f","currency":"ETB","when":[],"giveBack":"never","charges":[{{"code":"c","kind":"flat","amount":{n}}}]}}]}}"#
    );
    let limit = format!(
        r#"{{"code":"added","version":{n},"effectiveFrom":"{from}","limits":[],"ownGroups":[],"ownCurrency":"ETB"}}"#
    );
    let biller = format!(
        r#"{{"kind":"bill","currencyCode":"ETB","names":[{{"language":"en","text":"B{n}"}}],"category":"water","region":"r","amountRule":{{"kind":"range","partialAllowed":true,"overpayAllowed":false}},"fields":[]}}"#
    );
    let brand = format!(
        r##"{{"names":{{"en":"A{n}"}},"light":[{{"text":"#000000","background":"#ffffff"}}],"dark":[{{"text":"#ffffff","background":"#000000"}}],"logo":{{"square":"s.png","wide":"w.png","monochrome":"m.png"}},"fonts":["Inter"],"appIcon":"i.png","store":{{"en":"t"}},"support":{{"mail":"help"}},"imprint":"A"}}"##
    );
    [
        ("fees", "added", fee),
        ("limits", "added", limit),
        ("billers", "added", biller),
        ("brand", "default", brand),
    ]
}

// Verifies: QLT-053.
// A movement type and a country are not added here.
#[tokio::test(flavor = "multi_thread")]
async fn a_release_alone_adds_and_changes_a_fee_a_limit_a_biller_and_a_brand() {
    let (mut world, reader, module) = serving().await;
    let owner = Arc::new(Fees(Mutex::new(Mood::Agrees(Notice::None))));
    let module = module.with_owner(owner);
    let mut served = Vec::new();
    let mut bases = BTreeMap::new();
    for n in [1, 2] {
        for (kind, name, content) in added(n) {
            let title = format!("{kind}-{n}");
            let mut request = draft(kind, name, &content);
            request.title = Some(PersonalText::new(title.clone()));
            request.base_version = bases.get(kind).copied();
            let made = world.put(&module, request).await.unwrap().release;
            bases.insert(kind, *made.version_ids.first().unwrap());
            let release = made.id;
            let request = ValidateRequest {
                release_id: release,
            };
            let cause = Cause::operation("config.Validate");
            let found: Result<_, crate::Failed> = world
                .ctx
                .transaction(cause, async |tx| {
                    let allowed = admitted::<op::Validate>();
                    Ok(module.validate(tx, &allowed, request.clone()).await)
                })
                .await;
            let found = found
                .unwrap()
                .map(|r| kit_contract::Wire::write(&r))
                .unwrap();
            let found = found.to_string();
            assert!(!found.contains("OUTCOME_FAILED"), "{found}");
            approve(&world, &title);
            let done = schedule_titled(&mut world, &module, release, &title, PAST).await;
            assert!(done, "{title}: {found}");
            let active = module.activate_due(&mut world.ctx).await.unwrap();
            assert_eq!(active, 1, "{kind}");
        }
        assert!(reader.refresh(&mut world.ctx).await.unwrap());
        let documents = reader.snapshot().documents.clone();
        let values = added(n).map(|(kind, name, _)| {
            let key = (kind.to_owned(), name.to_owned());
            documents.get(&key).expect(kind).to_string()
        });
        served.push(values);
    }
    let (one, two) = (served.first().unwrap(), served.last().unwrap());
    assert!(one.iter().zip(two).all(|(a, b)| a != b));
}
