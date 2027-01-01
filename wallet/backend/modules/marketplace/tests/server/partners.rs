// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a stranger who applies, or a partner that was suspended, may not do.

use kit_contract::testing::COMPANY;
use kit_contract::{Approval, Caller};
use kit_ids::PartyId;
use marketplace::{MarketKeyEnvironment, Standing};
use serde_json::{Value, json};

use crate::world::{World, art, caller, id, partner, said};

fn documents() -> Value {
    json!({ "contractRef": "doc.contract", "dpaRef": "doc.dpa",
            "incidentContactsRef": "vault.contacts", "bankAccountRef": "vault.bank" })
}

fn refused(done: Result<Value, String>, code: &str) {
    assert_eq!(done, Err(code.to_owned()));
}

fn state(world: &World, end: &str) -> String {
    let id = id("ptn", end);
    world.one(&format!(
        "SELECT state FROM market.partner WHERE id = '{id}'"
    ))
}

// Verifies: MKT-001, MKT-003.
#[tokio::test(flavor = "multi_thread")]
async fn an_incomplete_application_and_an_unknown_organisation_are_refused() {
    let world = World::empty().await;
    let missing = [
        "contractRef",
        "dpaRef",
        "incidentContactsRef",
        "bankAccountRef",
    ];
    for (key, name) in (1..).zip(missing) {
        let mut request = documents();
        request.as_object_mut().unwrap().remove(name);
        refused(
            world.partner_does("ApplyAsPartner", key, request).await,
            "WLT-2201",
        );
    }
    for (key, standing) in (10..).zip([Standing::Unknown, Standing::Restricted, Standing::Closed]) {
        world.others.said().standing = standing;
        refused(
            world.partner_does("ApplyAsPartner", key, documents()).await,
            "WLT-2201",
        );
    }
    assert_eq!(world.one("SELECT count(*) FROM market.partner"), "0");
}

// Verifies: MKT-002.
// Example: MKT-002/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_application_is_queued_and_needs_two_persons() {
    let world = World::empty().await;
    let done = world
        .partner_does("ApplyAsPartner", 1, documents())
        .await
        .unwrap();
    assert_eq!(done["state"], "MARKET_PARTNER_STATE_CHECKING");
    // While the queue of staff is silent the application waits, and it is put there once.
    let waiting = "SELECT state FROM market.review_item";
    world.others.said().queue_silent = true;
    let (module, mut context) = (&world.module, world.context());
    assert_eq!(module.queue_reviews(&mut context).await.unwrap(), 0);
    assert_eq!(world.one(waiting), "waiting");
    world.others.said().queue_silent = false;
    assert_eq!(module.queue_reviews(&mut context).await.unwrap(), 1);
    assert_eq!(module.queue_reviews(&mut context).await.unwrap(), 0);
    assert_eq!(world.one(waiting), "queued");
    let queued = world.others.said().queued.clone();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].subject_id.as_str(), done["partnerId"]);
    refused(
        world.partner_does("ApplyAsPartner", 2, documents()).await,
        "WLT-2202",
    );
    let money = json!({ "currencyCode": "XAF", "minorUnits": "100" });
    let approve = json!({ "partnerId": done["partnerId"], "decision": "MARKET_DECISION_APPROVE",
        "reasonCode": "complete", "feeCode": "partner.share",
        "limits": { "perPayment": money, "perDay": money, "perMandate": money },
        "serviceLevels": { "availability": { "value": 990_000 }, "errors": { "value": 10_000 },
            "paymentSuccess": { "value": 900_000 }, "complaints": "3" } });
    let alone =
        caller("DecidePartner", Caller::Staff).showing(&[Approval::Permission, Approval::Reason]);
    let tried = world.ask(&alone, "DecidePartner", 3, approve.clone()).await;
    refused(tried, "WLT-0012");
    assert_eq!(world.one("SELECT state FROM market.partner"), "checking");
    let twice = world.as_module(
        "UPDATE market.partner SET state = 'approved', approved_by = changed_by,
         approved_second = changed_by",
    );
    assert!(twice.is_err());
    world.staff_do("DecidePartner", 4, approve).await.unwrap();
    assert_eq!(world.one("SELECT state FROM market.partner"), "active");
    let levels = "SELECT concat_ws(' ', level_availability, level_errors, level_success,
        level_complaints) FROM market.partner";
    assert_eq!(world.one(levels), "990000 10000 900000 3");
}

// Verifies: MKT-003, MKT-006.
#[tokio::test(flavor = "multi_thread")]
async fn a_suspended_partner_is_shut_out_and_cannot_apply_again() {
    let world = World::new().await;
    let organisation = PartyId::parse(COMPANY).unwrap();
    let mut context = world.context();
    let changed = world
        .module
        .organisation_changed(&mut context, organisation, Standing::Restricted)
        .await;
    assert_eq!(said(changed), "ok");
    assert_eq!(state(&world, "0a"), "suspended");
    assert!(world.may_use("0a", 1).await.contains("WLT-2203"));
    assert!(
        world
            .may_call("https://shop.example", "getProfile")
            .await
            .contains("WLT-2203")
    );
    refused(world.customer_opens(1, "0a").await, "WLT-2203");
    refused(
        world.partner_does("ApplyAsPartner", 2, documents()).await,
        "WLT-2202",
    );
    let put = json!({ "partnerId": id("ptn", "0a"), "kind": "MARKET_MINI_APP_KIND_WEB",
        "form": form(&art('d'), "https://shop.example") });
    refused(world.partner_does("PutMiniApp", 3, put).await, "WLT-2203");
    // The other partner is not touched.
    assert_eq!(world.may_use("0g", 1).await, "ok");
}

pub(crate) fn form(artifact: &str, address: &str) -> Value {
    json!({ "artifact": artifact, "scopes": ["MARKET_SCOPE_NAME"], "addresses": [address] })
}

// Verifies: MKT-005.
#[tokio::test(flavor = "multi_thread")]
async fn a_review_that_is_late_suspends_only_after_the_grace() {
    let world = World::new().await;
    let late = |days: u32| {
        world.seed(
            "market.partner",
            &format!(
                "UPDATE market.partner SET next_review = now() - interval '{days} days'
                 WHERE id = '{}'",
                id("ptn", "0a")
            ),
        );
    };
    late(29);
    let mut context = world.context();
    assert_eq!(world.module.suspend_overdue(&mut context).await.unwrap(), 0);
    late(31);
    assert_eq!(world.module.suspend_overdue(&mut context).await.unwrap(), 1);
    assert_eq!(state(&world, "0a"), "suspended");
    assert_eq!(state(&world, "0g"), "active");
}

// Verifies: MKT-004, MKT-015.
#[tokio::test(flavor = "multi_thread")]
async fn the_test_area_and_its_keys_stay_apart_from_live_data() {
    let world = World::new().await;
    let (mine, other) = (id("ptn", "0a"), id("ptn", "0g"));
    let looked = world
        .partner_does("GetTestArea", 1, json!({ "partnerId": other }))
        .await;
    refused(looked, "WLT-0004");
    world.seed(
        "market.test_customer",
        "UPDATE market.test_customer SET balance = 1",
    );
    let reset = world
        .partner_does("ResetTestArea", 2, json!({ "partnerId": mine }))
        .await;
    assert_eq!(
        reset.unwrap()["customers"][0]["balance"]["minorUnits"],
        "100000"
    );
    let others =
        format!("SELECT sum(balance) FROM market.test_customer WHERE partner_id = '{other}'");
    assert_eq!(world.one(&others), "3");
    let fingerprint = art('f');
    world.seed(
        "market.partner_key",
        &format!(
            "INSERT INTO market.partner_key (fingerprint, partner_id, environment, added_at,
             cause_id) VALUES ('{fingerprint}', '{mine}', 'test', now(), gen_random_uuid())"
        ),
    );
    let print = kit_contract::Hash::parse(&fingerprint).unwrap();
    let mut context = world.context();
    let module = &world.module;
    let live = module
        .key_owner(&mut context, &print, MarketKeyEnvironment::Live)
        .await;
    assert_eq!(live.unwrap(), None);
    let test = module
        .key_owner(&mut context, &print, MarketKeyEnvironment::Test)
        .await;
    assert_eq!(test.unwrap(), Some(partner("0a")));
}
