// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Deposit, deadlines, devices, places, quotes, warnings, moves, pauses, training and events.

use kit_contract::{Approval, Caller};
use kit_ids::{DeviceId, OutletId, PartyId};
use serde_json::{Value, json};

use crate::seed;
use crate::world::{ME, World};

fn me() -> PartyId {
    PartyId::parse(ME).unwrap()
}

/// The situation of the samples with money on the floats.
pub(crate) async fn network() -> World {
    let world = World::new().await;
    world.network();
    for number in 1..=2 {
        let wallet = seed::wallet(number).to_string();
        world.outside.state().balances.insert(wallet, 1_000_000);
    }
    world
}

pub(crate) fn money(amount: i64) -> Value {
    json!({"currencyCode": "ETB", "minorUnits": amount.to_string()})
}

pub(crate) fn fix(latitude: &str) -> Value {
    json!({"latitude": latitude, "longitude": "38.7600", "accuracyMetres": 20,
        "measuredAt": "2026-12-01T09:15:04.120Z", "source": "AGENT_LOCATION_SOURCE_DEVICE"})
}

pub(crate) fn withdrawal(amount: i64, fix: &Value) -> Value {
    json!({"outletId": seed::outlet(1), "amount": money(amount), "fix": fix})
}

impl World {
    async fn withdraw(&self, key: u32, request: Value) -> Result<Value, String> {
        let name = "PrepareFloatWithdrawal";
        self.send(World::ask(name, Caller::Agent, &[]), name, key, request)
            .await
    }

    async fn transfer(&self, key: u32, to: usize, amount: i64) -> Result<Value, String> {
        let name = "PrepareFloatTransfer";
        let request = json!({"outletId": seed::outlet(1), "toOutletId": seed::outlet(to),
            "amount": money(amount), "fix": fix("9.0100")});
        self.send(World::ask(name, Caller::Agent, &[]), name, key, request)
            .await
    }

    pub(crate) fn events(&self, kind: &str) -> String {
        // Each event about an outlet names its agent, and the one above where there is one.
        let strange = self.db.ask(
            "SELECT count(*) FROM agents.kit_outbox AS e
             JOIN agents.outlet AS o ON o.outlet_id = COALESCE(e.data::jsonb->>'outletId',
                e.data::jsonb->>'id')
             JOIN agents.agent AS a ON a.row_id = o.agent_row
             WHERE e.kind IN ('agent.statusChanged.v1', 'agent.rebalanceRequested.v1',
                'agent.cashHandoverQuestioned.v1') AND (
                e.data::jsonb->>'agentId' IS DISTINCT FROM a.party_id
                OR e.kind = 'agent.rebalanceRequested.v1' AND
                    e.data::jsonb->>'superAgentId' IS DISTINCT FROM a.super_agent_id
                OR e.kind = 'agent.cashHandoverQuestioned.v1' AND NOT EXISTS (
                    SELECT FROM agents.cash_service AS s
                    WHERE s.movement_id = e.data::jsonb->>'movementId'
                        AND s.customer_id = e.data::jsonb->>'partyId'))",
        );
        assert_eq!(strange, "0", "an event tells the wrong people");
        self.db.ask(&format!(
            "SELECT count(*) FROM agents.kit_outbox WHERE kind = '{kind}'"
        ))
    }

    async fn tended(&self) {
        let done = self.module.tend(&mut self.context(), 1).await;
        assert!(done.is_ok());
    }
}

// Verifies: AGT-005.
#[tokio::test(flavor = "multi_thread")]
async fn training_waits_until_the_deposit_has_arrived() {
    let world = World::new().await;
    let mut values = seed::values();
    values.classes[0].deposit_minor = Some(500);
    world.outside.state().values = Some(values);
    world.agent(ME, "approved");
    world
        .by_hand(&["UPDATE agents.agent SET deposit_minor = 500, deposit_currency = 'ETB'".into()]);
    let wallet = seed::wallet(1).to_string();
    world.outside.state().balances.insert(wallet.clone(), 499);
    let state = "SELECT state FROM agents.agent";
    world.tended().await;
    assert_eq!(world.db.ask(state), "approved");
    let calls = world.outside.state().calls.clone();
    assert!(
        calls.contains(&format!("restrict {wallet} true")),
        "{calls:?}"
    );
    // A balance that may be old is no arrival.
    world.outside.state().balances.insert(wallet, 500);
    world.outside.state().yes.insert("stale");
    world.tended().await;
    assert_eq!(world.db.ask(state), "approved");
    world.outside.state().yes.clear();
    world.tended().await;
    assert_eq!(world.db.ask(state), "training");
}

// Verifies: AGT-009.
#[tokio::test(flavor = "multi_thread")]
async fn a_record_that_is_not_activated_in_time_ends() {
    let world = World::new().await;
    world.agent(ME, "approved");
    world.agent(seed::OTHER_AGENT, "approved");
    world.by_hand(&[format!(
        "UPDATE agents.agent SET approved_at = now() - CASE party_id WHEN '{ME}' \
         THEN interval '61 days' ELSE interval '59 days' END"
    )]);
    world.by_hand(&[seed::outlet_row(1, ME)]);
    world.tended().await;
    let states = world.db.ask(
        "SELECT string_agg(state || ':' || coalesce(reason_code, '-'), ',' ORDER BY party_id) \
         FROM agents.agent",
    );
    assert_eq!(states, "terminating:not_activated,approved:-");
    assert_eq!(world.db.ask("SELECT state FROM agents.outlet"), "closed");
}

// Verifies: AGT-020, AGT-026.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_device_serves_nothing_from_then_on() {
    let world = network().await;
    world
        .withdraw(1, withdrawal(100, &fix("9.0100")))
        .await
        .unwrap();
    let device = DeviceId::parse(seed::DEVICE).unwrap();
    for _ in 0..2 {
        let done = world
            .module
            .device_removed(&mut world.context(), device)
            .await;
        assert!(done.is_ok());
    }
    let refused = world.withdraw(2, withdrawal(100, &fix("9.0100"))).await;
    assert_eq!(refused.unwrap_err(), "WLT-2053");
}

// Verifies: AGT-021, AGT-022, AGT-023.
// Example: AGT-021/a.
// Example: AGT-022/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_service_needs_a_fresh_exact_place_at_the_outlet() {
    let world = network().await;
    // About 75 m away with 20 m accuracy is too far, about 65 m is near.
    let far = world.withdraw(1, withdrawal(100, &fix("9.010678"))).await;
    assert_eq!(far.unwrap_err(), "WLT-2054");
    world
        .withdraw(2, withdrawal(100, &fix("9.010588")))
        .await
        .unwrap();
    let changes = [
        ("measuredAt", json!("2026-12-01T09:09:04.120Z")),
        ("measuredAt", json!("2026-12-01T09:20:04.120Z")),
        ("accuracyMetres", json!(101)),
        ("accuracyMetres", json!(0)),
        ("source", json!("AGENT_LOCATION_SOURCE_SIMULATED")),
        ("latitude", json!("91.0")),
    ];
    for (key, (field, value)) in changes.into_iter().enumerate() {
        let mut bad = fix("9.0100");
        bad[field] = value;
        let key = 10 + u32::try_from(key).unwrap();
        let refused = world.withdraw(key, withdrawal(100, &bad)).await;
        let code = refused.unwrap_err();
        assert!(
            ["WLT-2055", "WLT-0002"].contains(&code.as_str()),
            "{field}: {code}"
        );
    }
    let mut none = withdrawal(100, &fix("9.0100"));
    none.as_object_mut().unwrap().remove("fix");
    assert_eq!(world.withdraw(20, none).await.unwrap_err(), "WLT-0002");
    // A mobile class is checked against its area, not the outlet.
    let mut values = seed::values();
    values.classes[0].area = Some(vec![
        (90_000_000, 387_000_000),
        (90_000_000, 388_000_000),
        (91_000_000, 388_000_000),
        (91_000_000, 387_000_000),
    ]);
    world.outside.state().values = Some(values);
    world
        .withdraw(21, withdrawal(100, &fix("9.0500")))
        .await
        .unwrap();
    let outside = world.withdraw(22, withdrawal(100, &fix("9.2000"))).await;
    assert_eq!(outside.unwrap_err(), "WLT-2054");
}

// Verifies: AGT-035, AGT-036.
// Example: AGT-036/a.
#[tokio::test(flavor = "multi_thread")]
async fn float_is_quoted_only_where_it_covers_amount_and_fee() {
    let world = network().await;
    world.outside.state().fee = 5;
    let quote = world.transfer(1, 2, 100).await.unwrap();
    assert_eq!(quote["quote"]["total"]["minorUnits"], "105");
    world
        .outside
        .state()
        .balances
        .insert(seed::wallet(1).to_string(), 104);
    assert_eq!(world.transfer(2, 2, 100).await.unwrap_err(), "WLT-2056");
    assert_eq!(world.transfer(3, 1, 10).await.unwrap_err(), "WLT-2066");
    assert_eq!(world.transfer(4, 2, 0).await.unwrap_err(), "WLT-0002");
    assert_eq!(world.transfer(5, 2, -5).await.unwrap_err(), "WLT-0002");
    world.outside.state().fee = -1;
    assert_eq!(world.transfer(6, 2, 10).await.unwrap_err(), "WLT-0018");
    world.outside.state().fee = 0;
    world.outside.state().yes.insert("stale");
    assert_eq!(world.transfer(7, 2, 10).await.unwrap_err(), "WLT-2056");
    world.outside.state().yes.clear();
    world.outside.state().yes.insert("unverified");
    let refused = world.withdraw(8, withdrawal(10, &fix("9.0100"))).await;
    assert_eq!(refused.unwrap_err(), "WLT-0005");
    world.outside.state().yes.clear();
    world.by_hand(&["UPDATE agents.agent SET payout_account_ref = NULL".into()]);
    let refused = world.withdraw(9, withdrawal(10, &fix("9.0100"))).await;
    assert_eq!(refused.unwrap_err(), "WLT-0004");
}

// Verifies: AGT-030, AGT-031.
// Example: AGT-031/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_low_float_is_told_once_and_its_end_is_foreseen() {
    let world = network().await;
    let outlet = seed::outlet(1);
    world.by_hand(&[format!(
        "INSERT INTO agents.float_flow (movement_id, outlet_id, at, net_minor) \
         SELECT 'mov_01m8qedc00e0080000000000' || lpad(d::text, 2, '0'), '{outlet}', \
         date_trunc('day', now(), 'UTC') - d * interval '1 day' + interval '23 hours 59 minutes', \
         -800000 FROM generate_series(1, 14) AS d"
    )]);
    let float = seed::wallet(1).to_string();
    let id = OutletId::parse(&outlet).unwrap();
    let watch = async |balance: i64| {
        world
            .outside
            .state()
            .balances
            .insert(float.clone(), balance);
        let done = world.module.watch_float(&mut world.context(), id).await;
        assert!(done.is_ok());
        world.events("agent.floatLow.v1")
    };
    assert_eq!(watch(399_999).await, "1");
    assert_eq!(watch(1).await, "1", "once");
    assert_eq!(watch(440_000).await, "1", "not yet well above");
    assert_eq!(watch(1).await, "1");
    assert_eq!(watch(500_000).await, "1");
    assert_eq!(watch(399_999).await, "2");
    let ask = || World::ask("GetFloat", Caller::Agent, &[]);
    let request = json!({"outletId": outlet});
    let low = world
        .send(ask(), "GetFloat", 1, request.clone())
        .await
        .unwrap();
    assert_eq!(low["threshold"]["minorUnits"], "400000");
    assert_eq!(low["predictionKnown"], true);
    assert!(low["emptyAt"].is_string(), "{low}");
    world
        .outside
        .state()
        .balances
        .insert(float.clone(), 9_000_000);
    let high = world.send(ask(), "GetFloat", 2, request).await.unwrap();
    assert_eq!(high["lastsTheDay"], true);
}

// Verifies: AGT-024.
#[tokio::test(flavor = "multi_thread")]
async fn a_moved_outlet_serves_at_its_old_place_until_staff_decide() {
    let world = network().await;
    world.by_hand(&["UPDATE agents.outlet SET move_location = NULL, move_address = NULL".into()]);
    let new = json!({"latitude": "9.0500", "longitude": "38.7600", "accuracyMetres": 10,
        "measuredAt": "2026-12-01T09:15:04.120Z"});
    let request = json!({"outletId": seed::outlet(1), "addressText": "Road 7", "location": new});
    let ask = World::ask("RequestOutletMove", Caller::Agent, &[Approval::Approve]);
    world
        .send(ask, "RequestOutletMove", 1, request)
        .await
        .unwrap();
    let early = world.withdraw(2, withdrawal(10, &fix("9.0500"))).await;
    assert_eq!(early.unwrap_err(), "WLT-2054");
    let decide = |evidence: Value| {
        json!({"outletId": seed::outlet(1), "decision": "AGENT_DECISION_APPROVE",
            "evidence": evidence, "reasonCode": "seen"})
    };
    let staff = || {
        World::ask(
            "DecideOutletMove",
            Caller::Staff,
            &[Approval::Permission, Approval::Reason],
        )
    };
    let bare = world
        .send(staff(), "DecideOutletMove", 3, decide(json!([])))
        .await;
    assert_eq!(bare.unwrap_err(), "WLT-2051", "neither visit nor evidence");
    let proof = decide(json!([seed::outlet(1)]));
    world
        .send(staff(), "DecideOutletMove", 4, proof)
        .await
        .unwrap();
    assert_eq!(world.events("agent.outletMoved.v1"), "1");
    world
        .withdraw(5, withdrawal(10, &fix("9.0500")))
        .await
        .unwrap();
    let old = world.withdraw(6, withdrawal(10, &fix("9.0100"))).await;
    assert_eq!(old.unwrap_err(), "WLT-2054");
}

// Verifies: AGT-113.
#[tokio::test(flavor = "multi_thread")]
async fn a_paused_or_closed_outlet_serves_nothing_and_comes_back() {
    let world = network().await;
    let status = async |key, action: &str, until: Option<&str>| {
        let mut request = json!({"outletId": seed::outlet(1), "action": action});
        if let Some(until) = until {
            request["until"] = json!(until);
        }
        let ask = World::ask("SetOutletStatus", Caller::Agent, &[]);
        world.send(ask, "SetOutletStatus", key, request).await
    };
    let state = "SELECT state FROM agents.outlet WHERE float_wallet_id LIKE '%01'";
    let long = status(
        1,
        "AGENT_OUTLET_ACTION_PAUSE",
        Some("2026-12-01T13:15:05.000Z"),
    )
    .await;
    assert_eq!(long.unwrap_err(), "WLT-0002", "above agent.pauseMax");
    let pause = "AGENT_OUTLET_ACTION_PAUSE";
    status(2, pause, Some("2026-12-01T12:00:00.000Z"))
        .await
        .unwrap();
    let refused = world.withdraw(3, withdrawal(10, &fix("9.0100"))).await;
    assert_eq!(refused.unwrap_err(), "WLT-2066");
    world.by_hand(&[
        "UPDATE agents.outlet SET state_until = now() - interval '1 second' \
         WHERE state = 'paused'"
            .into(),
    ]);
    world.tended().await;
    assert_eq!(world.db.ask(state), "open");
    let close = "AGENT_OUTLET_ACTION_CLOSE_TEMPORARILY";
    let past = status(4, close, Some("2026-11-01T00:00:00.000Z")).await;
    assert_eq!(past.unwrap_err(), "WLT-0002");
    status(5, close, Some("2027-01-01T00:00:00.000Z"))
        .await
        .unwrap();
    assert_eq!(world.db.ask(state), "closed_temporarily");
    status(6, "AGENT_OUTLET_ACTION_REOPEN", None).await.unwrap();
    status(7, "AGENT_OUTLET_ACTION_CLOSE", None).await.unwrap();
    let again = status(8, "AGENT_OUTLET_ACTION_REOPEN", None).await;
    assert!(again.is_err(), "closed is final");
    assert_eq!(world.db.ask(state), "closed");
}

// Verifies: AGT-006.
// Example: AGT-006/a.
#[tokio::test(flavor = "multi_thread")]
async fn after_the_last_attempt_the_next_one_waits() {
    let world = World::new().await;
    world.agent(ME, "training");
    world.outside.state().score = 79;
    let attempt = async |key| {
        let request = json!({"courseVersion": "v1",
            "answers": [{"questionCode": "q1", "answerCode": "a"}]});
        let ask = World::ask("SubmitTest", Caller::Agent, &[]);
        world.send(ask, "SubmitTest", key, request).await
    };
    for key in 1..=3 {
        assert_eq!(attempt(key).await.unwrap()["passed"].as_bool(), None);
    }
    world.outside.state().score = 100;
    assert_eq!(attempt(4).await.unwrap_err(), "WLT-2052");
    world.by_hand(&["UPDATE agents.agent SET training_passed_at = NULL".into()]);
    assert_eq!(attempt(5).await.unwrap_err(), "WLT-2052");
    assert_eq!(
        world.db.ask("SELECT count(*) FROM agents.training_attempt"),
        "3"
    );
}

// Verifies: AGT-008, AGT-113.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_of_state_tells_an_event_without_personal_data() {
    let world = World::new().await;
    world.agent(ME, "training");
    world.by_hand(&[seed::outlet_row(1, ME)]);
    world.by_hand(&seed::equip_rows(1));
    assert!(
        world
            .module
            .advance(&mut world.context(), me())
            .await
            .is_ok()
    );
    assert!(
        world
            .module
            .advance(&mut world.context(), me())
            .await
            .is_ok()
    );
    assert_eq!(world.events("agent.registered.v1"), "1");
    assert_eq!(
        world.events("agent.statusChanged.v1"),
        "2",
        "agent and outlet"
    );
    let data = world
        .db
        .ask("SELECT string_agg(data, ' ') FROM agents.kit_outbox");
    for secret in ["sample text", "9.0100", "xac_"] {
        assert!(!data.contains(secret), "{secret} in {data}");
    }
}
