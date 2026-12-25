// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the code of a partner and a partner itself may not get through review and into the host.

use kit_contract::Caller;
use serde_json::{Value, json};

use crate::partners::form;
use crate::world::{World, art, caller, id};

fn put(end: &str, partner: &str, form: Value) -> Value {
    json!({ "partnerId": id("ptn", partner), "miniAppId": id("mna", end),
            "kind": "MARKET_MINI_APP_KIND_WEB", "form": form })
}

fn draft(number: u32, revision: u32) -> Value {
    json!({ "miniAppId": id("mna", "0a"), "versionNumber": number, "revision": revision })
}

pub(crate) fn review(number: u32, revision: u32, artifact: &str) -> Value {
    let items: Vec<Value> = [
        "SECURITY",
        "PRIVACY",
        "TEXTS",
        "PRICES",
        "ACCESSIBILITY",
        "CONTENT",
        "PERFORMANCE",
        "AGE",
    ]
    .iter()
    .map(|item| json!({ "item": format!("MARKET_CHECK_ITEM_{item}"), "passed": true }))
    .collect();
    json!({ "miniAppId": id("mna", "0a"), "versionNumber": number, "revision": revision,
            "artifact": artifact, "decision": "MARKET_REVIEW_DECISION_APPROVE",
            "checklist": items })
}

// Verifies: MKT-012.
#[tokio::test(flavor = "multi_thread")]
async fn an_address_list_holds_only_plain_https_origins() {
    let world = World::new().await;
    let hostile = [
        "https://*.shop.example",
        "https://10.0.0.1",
        "https://[::1]",
        "https://shop.example:8443",
        "https://user@shop.example",
        "http://shop.example",
        "https://sh\u{43e}p.example",
        "https://Shop.example",
        "https://shop.example/path",
        "https://shop.example.",
        "https://localhost",
    ];
    for (key, address) in (1..).zip(hostile) {
        let request = put("0h", "0a", form(&art('d'), address));
        let done = world.partner_does("PutMiniApp", key, request).await;
        assert_eq!(done, Err("WLT-0002".to_owned()), "{address}");
    }
    let mut request = put("0h", "0a", form(&art('d'), "https://shop.example"));
    request["form"]["capabilities"] = json!(["camera"]);
    let done = world.partner_does("PutMiniApp", 50, request).await;
    assert_eq!(done, Err("WLT-0002".to_owned()));
    for (function, origin) in [
        ("getProfile", "https://evil.example"),
        ("sendSms", "https://shop.example"),
    ] {
        assert!(world.may_call(origin, function).await.contains("WLT-2230"));
    }
    assert_eq!(
        world
            .may_call("https://shop.example", "requestPayment")
            .await,
        "ok"
    );
}

// Verifies: MKT-010, MKT-014.
#[tokio::test(flavor = "multi_thread")]
async fn a_review_counts_only_for_what_was_seen_and_nothing_changes_after_it() {
    let world = World::new().await;
    let made = put("0a", "0a", form(&art('b'), "https://shop.example"));
    world.partner_does("PutMiniApp", 1, made).await.unwrap();
    // A check that fails or is not run leaves the draft where it is.
    world.others.said().missing = vec![marketplace::MarketAutomaticCheck::Size];
    let held = world
        .partner_does("SubmitVersion", 2, draft(2, 1))
        .await
        .unwrap();
    assert_eq!(held["state"], "MARKET_VERSION_STATE_DRAFT");
    world.others.said().missing.clear();
    let again = put("0a", "0a", form(&art('d'), "https://shop.example"));
    world.partner_does("PutMiniApp", 3, again).await.unwrap();
    let old = world.partner_does("SubmitVersion", 4, draft(2, 1)).await;
    assert_eq!(old, Err("WLT-0006".to_owned()));
    world
        .partner_does("SubmitVersion", 5, draft(2, 2))
        .await
        .unwrap();
    for (key, stale) in [(6, review(2, 1, &art('d'))), (7, review(2, 2, &art('b')))] {
        let done = world.staff_do("ReviewVersion", key, stale).await;
        assert_eq!(done, Err("WLT-0006".to_owned()));
    }
    let mut partly = review(2, 2, &art('d'));
    partly["checklist"].as_array_mut().unwrap().pop();
    let done = world.staff_do("ReviewVersion", 8, partly).await;
    assert_eq!(done, Err("WLT-0002".to_owned()));
    world
        .staff_do("ReviewVersion", 9, review(2, 2, &art('d')))
        .await
        .unwrap();
    let change = format!(
        "UPDATE market.version SET artifact = '{}' WHERE mini_app_id = '{}' AND number = 2",
        art('9'),
        id("mna", "0a")
    );
    assert!(world.as_module(&change).is_err());
    // The next change is another version; the reviewed one keeps its content and artifact.
    let next = put("0a", "0a", form(&art('d'), "https://shop.example"));
    let next = world.partner_does("PutMiniApp", 10, next).await.unwrap();
    assert_eq!(next["versionNumber"], 3);
    let same = world.partner_does("SubmitVersion", 11, draft(3, 1)).await;
    assert_eq!(same, Err("WLT-0002".to_owned()));
}

// Verifies: MKT-018.
#[tokio::test(flavor = "multi_thread")]
async fn age_and_opening_hours_are_those_of_the_approved_version() {
    let world = World::new().await;
    let hours = |day: u32| {
        world.seed(
            "market.version",
            &format!(
                "UPDATE market.version SET age_limit = 18, opening_hours =
                 '[{{\"day\":{day},\"opensMinute\":0,\"closesMinute\":1440}}]'"
            ),
        );
    };
    hours(1);
    for (key, age) in [(1, None), (2, Some(17))] {
        world.others.said().age = age;
        assert_eq!(
            world.customer_opens(key, "0a").await,
            Err("WLT-2204".to_owned())
        );
    }
    world.others.said().age = Some(18);
    // The clock of the module says Tuesday.
    let closed = world.customer_opens(3, "0a").await.unwrap();
    assert_ne!(closed["open"], true);
    hours(2);
    let open = world.customer_opens(4, "0a").await.unwrap();
    assert_eq!(open["open"], true);
}

// Verifies: MKT-017.
#[tokio::test(flavor = "multi_thread")]
async fn another_artifact_is_refused_and_stops_only_when_the_platform_confirms_it() {
    let world = World::new().await;
    let opens = caller("OpenMiniApp", Caller::Customer);
    let claim = json!({ "miniAppId": id("mna", "0a"), "servedArtifact": art('9') });
    let done = world.ask(&opens, "OpenMiniApp", 1, claim).await;
    assert_eq!(done, Err("WLT-2225".to_owned()));
    assert_eq!(world.others.alerts(), ["host_reports_other_artifact"]);
    assert_eq!(world.may_use("0a", 1).await, "ok");
    let served = (id("mna", "0a"), 1);
    world.others.said().served.insert(served, art('9'));
    assert_eq!(
        world.customer_opens(2, "0a").await,
        Err("WLT-2225".to_owned())
    );
    assert!(world.may_use("0a", 1).await.contains("WLT-2203"));
    assert!(world.others.alerts().contains(&"served_artifact_differs"));
}

// Verifies: MKT-016.
#[tokio::test(flavor = "multi_thread")]
async fn a_rollout_takes_its_time_and_nobody_falls_out_of_it() {
    let world = World::new().await;
    world.add_version("0a", 2, "approved", &art('b'));
    let start = json!({ "miniAppId": id("mna", "0a"), "versionNumber": 2 });
    world
        .partner_does("StartRollout", 1, start.clone())
        .await
        .unwrap();
    let mut context = world.context();
    let later = kit_ids::Instant::parse("2027-06-01T00:00:00.000Z").unwrap();
    world.clock.set(later);
    assert_eq!(
        world.module.advance_rollouts(&mut context).await.unwrap(),
        0
    );
    let again = world.partner_does("StartRollout", 2, start).await;
    assert_eq!(again, Err("WLT-2225".to_owned()));
    let app = id("mna", "0a");
    for jump in [
        "rollout_share = 1000000",
        "step_since = now() - interval '2 days'",
        "step_seconds = 3600",
        "rollout_steps = '{10000,1000000}'",
    ] {
        let tried =
            format!("UPDATE market.version SET {jump} WHERE mini_app_id = '{app}' AND number = 2");
        assert!(world.as_module(&tried).is_err(), "{jump}");
    }
    let got = || {
        world.one(&format!(
            "SELECT coalesce(string_agg(n::text, ',' ORDER BY n), '') FROM
             generate_series(1, 300) AS n CROSS JOIN LATERAL
             market.offered('{app}', 'person-' || n) AS o WHERE o.number = 2 AND o.served"
        ))
    };
    let mut before: Vec<String> = Vec::new();
    for _ in 0..3 {
        let now: Vec<String> = got()
            .split(',')
            .filter(|n| !n.is_empty())
            .map(String::from)
            .collect();
        assert!(before.iter().all(|n| now.contains(n)));
        before = now;
        world.a_day_passes();
        assert_eq!(
            world.module.advance_rollouts(&mut context).await.unwrap(),
            1
        );
    }
    assert_eq!(got().split(',').count(), 300);
    world.a_day_passes();
    assert_eq!(
        world.module.advance_rollouts(&mut context).await.unwrap(),
        1
    );
    assert_eq!(world.may_use("0a", 2).await, "ok");
    assert!(world.may_use("0a", 1).await.contains("WLT-2225"));
}
