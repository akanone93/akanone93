// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Registration: two signatures over the digest, every check of §15.2, and in `live` a report
//! for exactly this build and these settings.

use connectors::{ConnectorApi as _, ConnectorUse, OperationKind, Registration, Signed};
use proofs::Env;
use serde_json::{Value, json};

use crate::reports::report;
use crate::signed::{digest_in, document, release, release_at};
use crate::signer::{STRANGER, sign_report};
use crate::world::{START, World, good, operation, registration};

type Change = fn(&mut Value);

/// Releases one signed document with the registration that carries its digest.
async fn take(
    world: &World,
    mut registration: Registration,
    change: impl Fn(&mut Value),
    tamper: impl Fn(&mut Signed),
    r#use: ConnectorUse,
) -> String {
    let mut written = document(&registration, r#use);
    change(&mut written);
    let mut signed = release(&[("net-a", &written)]);
    registration.digest = digest_in(&signed, "net-a");
    tamper(&mut signed);
    let mut answer = good(&registration);
    answer.said.digest = registration.digest;
    *world.around.sim.health.lock().unwrap() = Some(answer);
    let mut held = crate::sim::credential(
        "client",
        &"ab".repeat(8),
        connectors::ConnectorCredentialState::Current,
    );
    held.tested_at = Some(kit_ids::Instant::from_unix_millis(START).unwrap());
    *world.around.sim.credentials.lock().unwrap() = vec![held];
    let mut ctx = world.context();
    let done = world
        .module
        .register(&mut ctx, &registration, r#use, &signed)
        .await;
    match done {
        Ok(()) => "taken".to_owned(),
        Err(refused) => format!("{refused:?}"),
    }
}

async fn plain(world: &World, registration: Registration, r#use: ConnectorUse) -> String {
    take(world, registration, |_| (), |_| (), r#use).await
}

fn in_use(world: &World) -> String {
    world.db.ask(
        "SELECT coalesce(string_agg(connector_id || ':' || use || ':' || version, ' '), '-') \
         FROM connector.registration",
    )
}

// Verifies: CNX-104.
#[tokio::test]
async fn without_two_signatures_over_exactly_these_documents_nothing_changes() {
    let world = World::new().await;
    let tamperings: [fn(&mut Signed); 4] = [
        |s| s.signatures.truncate(1),
        |s| s.signatures[1] = s.signatures[0].clone(),
        |s| s.signatures[1].bytes[0] ^= 1,
        |s| s.members[0].content.push(b' '),
    ];
    for tamper in tamperings {
        let prepared = ConnectorUse::Prepared;
        let refused = take(&world, registration("net-a"), |_| (), tamper, prepared).await;
        assert!(refused.contains("WLT-1608"), "{refused}");
    }
    // A registration with another digest than the one signed.
    let other = registration("net-a");
    let written = document(&other, ConnectorUse::Prepared);
    let signed = release(&[("net-a", &written)]);
    let mut ctx = world.context();
    let refused = world
        .module
        .register(&mut ctx, &other, ConnectorUse::Prepared, &signed)
        .await;
    assert!(format!("{refused:?}").contains("WLT-1608"));
    assert_eq!(in_use(&world), "-");
}

// Verifies: CFG-115 (U), CNX-101.
#[test]
fn a_document_of_a_connector_fits_its_format_and_says_what_its_manifest_says() {
    let good = document(&registration("net-a"), ConnectorUse::Active);
    let mut found = Vec::new();
    configuration::checks::shape("connectors", "net-a", &good, &mut found);
    assert!(found.is_empty(), "{found:?}");
    assert!(connectors::usable(&good, "net-a"));
    assert!(!connectors::usable(&good, "net-b"));
    let changes: [Change; 6] = [
        |d| d["version"] = json!("1.4.1"),
        |d| d["types"] = json!([]),
        |d| d["settings"]["unknown"] = json!(1),
        |d| d["limits"] = json!({"connector.timeout": 1}),
        |d| d["callback_sender"]["signed_parts"] = json!(["body"]),
        |d| d["manifest"]["addresses"][0]["host"] = json!("*.example.org"),
    ];
    for (number, change) in changes.iter().enumerate() {
        let mut bad = good.clone();
        change(&mut bad);
        assert!(!connectors::usable(&bad, "net-a"), "change {number}");
    }
    // A credential has no place in the document.
    let mut bad = good;
    bad["password"] = json!("x");
    configuration::checks::shape("connectors", "net-a", &bad, &mut found);
    assert!(
        found.iter().any(|f| f.place.ends_with("password")),
        "{found:?}"
    );
}

// Verifies: CNX-101, CNX-006.
#[tokio::test]
async fn each_failed_check_of_the_document_refuses_the_release() {
    let world = World::new().await;
    let prepared = ConnectorUse::Prepared;
    assert_eq!(
        plain(&world, registration("net-a"), prepared).await,
        "taken"
    );
    let changes: [(&str, Change); 10] = [
        ("WLT-1611", |d| {
            d["manifest"]["types"][0]["operations"][0]["not_found_after"] = json!("3 min");
        }),
        ("WLT-1611", |d| {
            d["version"] = json!("1.4.1");
        }),
        ("WLT-1611", |d| {
            d["manifest"]["types"][0]["operations"][0]["value"] = json!(false);
        }),
        ("WLT-1611", |d| {
            d["manifest"]["types"][0]["operations"][0]["messages"][0] = json!({});
        }),
        ("WLT-1611", |d| {
            d["settings"]["unknown"] = json!(1);
        }),
        ("WLT-1611", |d| {
            d["limits"] = json!({"connector.timeout": 1});
        }),
        ("WLT-1611", |d| {
            d["callback_sender"]["signed_parts"] = json!(["body"]);
        }),
        ("WLT-1617", |d| {
            d["manifest"]["addresses"][0]["host"] = json!("*.example.org");
        }),
        ("WLT-1617", |d| {
            d["manifest"]["addresses"][0]["host"] = json!("10.0.0.1");
        }),
        ("WLT-1617", |d| {
            d["manifest"]["addresses"] = json!([]);
        }),
    ];
    for (code, change) in changes {
        let active = ConnectorUse::Active;
        let refused = take(&world, registration("net-a"), change, |_| (), active).await;
        assert!(refused.contains(code), "{code}: {refused}");
    }
    // A taken program offers to send money through an operation without money.
    let mut sly = registration("net-a");
    sly.operations[0] = operation("SendPayment", OperationKind::Effect);
    let refused = plain(&world, sly, ConnectorUse::Active).await;
    assert!(refused.contains("WLT-1611"), "{refused}");
    // What contract §10 demands is not offered.
    let mut poor = registration("net-a");
    poor.operations.remove(0);
    let refused = plain(&world, poor, ConnectorUse::Active).await;
    assert!(refused.contains("WLT-1611"), "{refused}");
    assert_eq!(in_use(&world), "net-a:prepared:1.4.0");
    let active = ConnectorUse::Active;
    assert_eq!(plain(&world, registration("net-a"), active).await, "taken");
    let told = "SELECT count(*) FROM connector.kit_outbox WHERE kind LIKE 'connector.activated.v%'";
    assert_eq!(world.db.ask(told), "1", "published once");
}

fn simulated(world: &World) {
    *world.around.env.lock().unwrap() = Env::Live;
}

// Verifies: CNX-092.
#[tokio::test]
async fn a_simulator_is_never_registered_in_live() {
    let world = World::new().await;
    simulated(&world);
    let prepared = ConnectorUse::Prepared;
    // It says so, or it calls itself a program and is known by its address.
    let says: [fn(&mut Value); 3] = [
        |d| d["manifest"]["simulator"] = json!(true),
        |d| {
            d["manifest"]
                .as_object_mut()
                .into_iter()
                .for_each(|m| drop(m.remove("simulator")));
        },
        |d| d["manifest"]["addresses"][0]["host"] = json!("sim.example.org"),
    ];
    for change in says {
        let refused = take(&world, registration("net-a"), change, |_| (), prepared).await;
        assert!(refused.contains("WLT-1614"), "{refused}");
    }
    assert_eq!(in_use(&world), "-");
}

// Verifies: CNX-101, VER-110.
// Example: CNX-101/a.
// Example: VER-110/a.
#[tokio::test]
async fn live_needs_a_passed_report_for_exactly_this_build_and_these_settings() {
    let world = World::new().await;
    simulated(&world);
    let active = ConnectorUse::Active;
    let prepared = ConnectorUse::Prepared;
    assert_eq!(
        plain(&world, registration("net-a"), prepared).await,
        "taken"
    );
    let written = document(&registration("net-a"), active);
    let schema = &written["manifest"]["settings_schema"];
    let behaviour = connectors::behaviour_hash(schema, &written["settings"]);
    let keep = |n: u8, age: i64, build: &str, hash: &str| {
        let mut r = report(n, START - age);
        r.build_id = kit_contract::Hash::parse(&build.repeat(32)).unwrap();
        r.behaviour_hash = kit_contract::Hash::parse(hash).unwrap();
        sign_report(&mut r, 6);
        r
    };
    let day = 86_400_000;
    // Another build, another setting, and one that was too old when it was stored by hand.
    let mut stranger = keep(3, 0, "09", &behaviour);
    sign_report(&mut stranger, STRANGER);
    for wrong in [
        keep(1, 0, "01", &behaviour),
        keep(2, 0, "09", &"cc".repeat(32)),
        stranger,
        keep(4, 181 * day, "09", &behaviour),
    ] {
        store(&world, &wrong);
        let refused = plain(&world, registration("net-a"), active).await;
        assert!(refused.contains("WLT-1610"), "{refused}");
        assert_eq!(in_use(&world), "net-a:prepared:1.4.0");
    }
    let pushed = world.by_hand("UPDATE connector.registration SET use = 'active', env = 'live'");
    assert!(pushed.is_err());
    store(&world, &keep(5, 0, "09", &behaviour));
    assert_eq!(plain(&world, registration("net-a"), active).await, "taken");
    // A setting that differs between test and live changes nothing that was proven.
    let participant = |d: &mut Value| d["settings"]["participant"] = json!("live");
    let kept = take(&world, registration("net-a"), participant, |_| (), active).await;
    assert_eq!(kept, "taken");
    // A changed mapping is a changed connector; the present one stays in use.
    let mapping = |d: &mut Value| d["settings"]["mapping"] = json!("2");
    let refused = take(&world, registration("net-a"), mapping, |_| (), active).await;
    assert!(refused.contains("WLT-1610"), "{refused}");
    let mut newer = registration("net-a");
    newer.version = "1.4.1".to_owned();
    let refused = plain(&world, newer, active).await;
    assert!(refused.contains("WLT-1610"), "{refused}");
    assert_eq!(in_use(&world), "net-a:active:1.4.0");
    // The age counts only when the connector becomes active.
    world.advance(181 * day);
    assert_eq!(plain(&world, registration("net-a"), active).await, "taken");
}

// Verifies: RSK-112 (U, I).
#[tokio::test(flavor = "multi_thread")]
async fn an_outside_model_without_a_check_in_time_gives_no_answer() {
    let world = World::new().await;
    let day = 86_400_000;
    let model = |checked_on: &str| connectors::ModelCheck {
        owner: "head_of_risk".to_owned(),
        version: "7".to_owned(),
        checked_on: checked_on.to_owned(),
    };
    let with = |check: Option<connectors::ModelCheck>| {
        let mut r = registration("net-a");
        let scores = operation("ScorePayment", OperationKind::Reading);
        r.operations.push(scores);
        r.rules.model = check;
        r
    };
    let signed = |d: &mut Value| {
        d["model"] = json!({"owner": "head_of_risk", "version": "7", "checked_on": "2026-11-01",
            "hits": 61, "false_alarms": 9, "change": 3, "group_difference": 4});
    };
    // Active without a check, with another one than was signed, or with one that found nothing.
    let active = ConnectorUse::Active;
    let checked = || with(Some(model("2026-11-01")));
    let without = plain(&world, with(None), active).await;
    assert!(without.contains("WLT-1611"), "{without}");
    let other = take(
        &world,
        with(Some(model("2026-11-02"))),
        signed,
        |_| (),
        active,
    )
    .await;
    assert!(other.contains("WLT-1611"), "{other}");
    for name in [
        "hits",
        "false_alarms",
        "change",
        "group_difference",
        "owner",
        "version",
    ] {
        let less = |d: &mut Value| {
            signed(d);
            d["model"].as_object_mut().unwrap().remove(name);
        };
        let refused = take(&world, checked(), less, |_| (), active).await;
        assert!(refused.contains("WLT-1611"), "{name}: {refused}");
    }
    assert_eq!(
        take(&world, checked(), signed, |_| (), active).await,
        "taken"
    );
    world
        .by_hand("UPDATE connector.health SET state = 'healthy'")
        .unwrap();

    let ask = async |n: u8, operation: &str| {
        let caller =
            crate::calls::admitted::<connectors::op::CallDirect>(kit_contract::Module::Identity);
        let request = crate::calls::direct(&world, n, operation, crate::calls::BODY);
        let mut ctx = world.context();
        let done = world.module.call_direct(&mut ctx, &caller, request).await;
        done.map(drop).map_err(|refused| format!("{refused:?}"))
    };
    let sent = || world.around.sim.received.lock().unwrap().len();
    let before = sent();
    // Nobody said how old a check may be.
    let refused = ask(1, "ScorePayment").await.unwrap_err();
    assert!(refused.contains("CONNECTOR_CLOSED"), "{refused}");
    world.around.settings.lock().unwrap().model_review_months = Some(12);
    assert_eq!(sent(), before);
    ask(2, "ScorePayment").await.unwrap();
    assert_eq!(sent(), before + 1);
    // A check that has become too old: the model is silent, the rest of the connector works.
    world.advance(332 * day);
    world
        .by_hand("UPDATE connector.health SET state = 'healthy'")
        .unwrap();
    let refused = ask(3, "ScorePayment").await.unwrap_err();
    assert!(refused.contains("CONNECTOR_CLOSED"), "{refused}");
    ask(4, "LookUpBill").await.unwrap();
    assert_eq!(sent(), before + 2);
}

// Verifies: CNX-115 (U, I).
#[tokio::test]
async fn nothing_goes_live_whose_supplier_and_way_out_are_not_named() {
    let world = World::new().await;
    simulated(&world);
    let active = ConnectorUse::Active;
    let first = plain(&world, registration("net-a"), ConnectorUse::Prepared).await;
    assert_eq!(first, "taken");
    let written = document(&registration("net-a"), active);
    let schema = &written["manifest"]["settings_schema"];
    let behaviour = connectors::behaviour_hash(schema, &written["settings"]);
    let mut passed = report(1, START);
    passed.build_id = kit_contract::Hash::parse(&"09".repeat(32)).unwrap();
    passed.behaviour_hash = kit_contract::Hash::parse(&behaviour).unwrap();
    sign_report(&mut passed, 6);
    store(&world, &passed);
    let wrong: [(&str, Value); 12] = [
        ("/supplier", Value::Null),
        ("/supplier/name", json!(" ")),
        ("/supplier/function", Value::Null),
        ("/supplier/data_classes", json!([])),
        ("/supplier/places", json!(["XX", ""])),
        ("/supplier/places", json!("XX")),
        ("/supplier/subcontractors", Value::Null),
        ("/supplier/service_stops", json!("no")),
        ("/supplier/leaving/plan", json!("")),
        ("/supplier/leaving/tested_on", Value::Null),
        ("/supplier/leaving/tested_on", json!("2026-02-30")),
        ("/supplier/leaving/tested_on", json!("2027-01-01")),
    ];
    for (place, value) in wrong {
        // Null stands for a member that is not there.
        let change = |d: &mut Value| {
            let (parent, name) = place.rsplit_once('/').unwrap();
            let parent = d.pointer_mut(parent).unwrap().as_object_mut().unwrap();
            if value.is_null() {
                parent.remove(name).unwrap();
            } else {
                parent.insert(name.to_owned(), value.clone());
            }
        };
        let refused = take(&world, registration("net-a"), change, |_| (), active).await;
        assert!(refused.contains("WLT-1611"), "{place}: {refused}");
        assert_eq!(in_use(&world), "net-a:prepared:1.4.0");
    }
    let without = |d: &mut Value| {
        d.as_object_mut().unwrap().remove("supplier");
    };
    // It may wait prepared, and in a test environment nothing is asked.
    let prepared = ConnectorUse::Prepared;
    let waits = take(&world, registration("net-a"), without, |_| (), prepared).await;
    assert_eq!(waits, "taken");
    assert_eq!(plain(&world, registration("net-a"), active).await, "taken");
}

/// Writes a report as somebody with the rights of the module could.
fn store(world: &World, report: &connectors::ConnectorReport) {
    use kit_contract::Wire as _;
    let text = report.write().to_string();
    let statement = format!(
        "INSERT INTO connector.conformance_report (id, connector_name, version, build_id, \
         behaviour_hash, against, passed, finished_at, report) SELECT '{}', \
         r ->> 'connectorName', r ->> 'version', r ->> 'buildId', r ->> 'behaviourHash', \
         r ->> 'against', true, (r ->> 'finishedAt')::timestamptz, r \
         FROM (SELECT '{text}'::jsonb AS r) AS n",
        report.id.as_str()
    );
    world.by_hand(&statement).unwrap();
}

// Verifies: CNX-104.
#[tokio::test]
async fn an_older_release_and_another_one_than_signed_replace_nothing() {
    let world = World::new().await;
    let prepared = ConnectorUse::Prepared;
    let mut ctx = world.context();
    let mut registered = registration("net-a");
    let written = document(&registered, prepared);
    let older = release_at(&[("net-a", &written)], START - 2000);
    registered.digest = digest_in(&older, "net-a");
    let module = &world.module;
    let mut misnamed = registered.clone();
    misnamed.document_id = "cfg_01m8qedc00e008000000000002".to_owned();
    let refused = module.register(&mut ctx, &misnamed, prepared, &older).await;
    assert!(format!("{refused:?}").contains("WLT-1608"), "{refused:?}");
    assert_eq!(
        plain(&world, registration("net-a"), prepared).await,
        "taken"
    );
    let replayed = module
        .register(&mut ctx, &registered, prepared, &older)
        .await;
    assert!(format!("{replayed:?}").contains("1613"), "{replayed:?}");
}
