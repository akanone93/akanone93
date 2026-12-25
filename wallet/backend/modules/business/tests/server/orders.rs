// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Orders and votes: who counts, what is counted once, and what an end of an order hands over.

#![expect(
    clippy::disallowed_methods,
    reason = "a test builds what the request layer would have proven"
)]

use business::Facts;
use kit_contract::testing::{COMPANY, OTHER_PERSON, PERSON};
use kit_contract::{
    ActingFor, Approval, Approved, Assurance, Body, Call, Caller, Channel, Code, Device, EntityRef,
    Halted, Hash, Principal, Session, Strength, UuidText,
};
use kit_ids::{ApprovalId, CellId, DeviceId, Instant, PartyId, SessionId, WalletId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::asking::{party, refused};
use crate::world::{World, caller, id, member, operation, uuid};

/// The content that the sample confirmations of the kit name.
fn hash() -> String {
    "0".repeat(64)
}

impl World {
    /// Company `a` with `PERSON`, `OTHER_PERSON` and `h` as active users with all rights.
    pub(crate) async fn three() -> Self {
        let world = Self::pair().await;
        world.seed(&member("a", &id("pty", "h"), "active", true));
        world
    }

    /// `movement.awaitingApproval` of a payment of 1,000 that `creator` prepared.
    pub(crate) async fn awaits(&self, end: &str, creator: &str) -> Result<String, String> {
        let amount = Money::new(Currency::parse("XAF").unwrap(), 1000);
        let facts = Facts {
            organisation: party(COMPANY),
            creator: PartyId::parse(creator).unwrap(),
            wallet: WalletId::parse(&id("wal", "a")).unwrap(),
            amount,
            movement_type: "payment_send".to_owned(),
            content_hash: hash(),
            target: id("wal", "h"),
            deadline: None,
        };
        let waiting = id("mov", end);
        self.others
            .said()
            .engine
            .facts
            .insert(waiting.clone(), facts);
        let mut context = self.context();
        let done = self.module.awaits_approval(&mut context, &waiting).await;
        done.map_err(|fault| fault.to_string())?;
        Ok(self.one(&format!(
            "SELECT id FROM business.orders WHERE content_id = '{waiting}'"
        )))
    }

    pub(crate) fn order_state(&self, order: &str) -> String {
        self.one(&format!(
            "SELECT state FROM business.orders WHERE id = '{order}'"
        ))
    }
}

pub(crate) fn vote(order: &str, decision: &str) -> Value {
    json!({ "orderId": order, "contentVersion": 1, "contentHash": hash(),
        "decision": format!("BUSINESS_DECISION_{decision}") })
}

/// `PERSON`, or `OTHER_PERSON`, approves or declines; each approval is one of its own.
pub(crate) async fn decides(
    world: &World,
    other: bool,
    key: u32,
    request: Value,
) -> Result<Value, String> {
    decides_on(world, Channel::App, other, key, request).await
}

pub(crate) async fn decides_on(
    world: &World,
    channel: Channel,
    other: bool,
    key: u32,
    request: Value,
) -> Result<Value, String> {
    let person = if other { OTHER_PERSON } else { PERSON };
    let approval = (request["decision"] == "BUSINESS_DECISION_APPROVE").then(|| {
        let id = ApprovalId::parse(&format!("apr_01jv000000e00800000000{key:04}")).unwrap();
        let act = Code::parse("payment_send").unwrap();
        Approved::proven(id, Strength::Approve, act, Hash::parse(&hash()).unwrap())
    });
    let session = Session::proven(
        SessionId::parse("ses_01jv000000e00800000000000e").unwrap(),
        party(person),
        Hash::parse(&hash()).unwrap(),
    );
    let at_cell = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
    let device = Device {
        id: DeviceId::parse("dev_01jv000000e00800000000000d").unwrap(),
        assurance: Assurance::Al3,
    };
    let rights = operation("DecideApproval").of_others();
    let rights = rights.map(|name| Code::parse(name).unwrap());
    let company = EntityRef::parse(COMPANY).unwrap();
    let principal = Principal::person(at_cell, channel, Caller::Business, session, approval)
        .unwrap()
        .on_device(device)
        .acting(ActingFor::proven(company, rights));
    let deadline = Instant::parse("2027-01-01T00:00:00.000Z").unwrap();
    let nonce = format!("00000000-0000-4000-8000-{key:012}");
    let call = Call::new(principal, deadline).with_key(UuidText::parse(&nonce).unwrap());
    match world
        .call(&call, "DecideApproval", Body::new(request))
        .await
    {
        Ok(body) => Ok(body.into_value()),
        Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
        Err(Halted::Unknown(unknown)) => Err(format!("unknown {}", unknown.code())),
    }
}

// Verifies: BUS-010, BUS-011, BUS-017.
// Example: BUS-010/b.
// Example: BUS-011/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_persons_beside_the_creator_approve_when_no_rule_matches() {
    let world = World::three().await;
    let order = world.awaits("a", &id("pty", "h")).await.unwrap();
    assert_eq!(
        world.one("SELECT requirement ->> 'total' FROM business.orders"),
        "2"
    );
    let first = decides(&world, false, 1, vote(&order, "APPROVE")).await;
    assert_eq!(first.unwrap()["state"], "BUSINESS_ORDER_STATE_WAITING");
    refused(
        decides(&world, false, 2, vote(&order, "APPROVE")).await,
        "WLT-2154",
    );
    let repeated = decides(&world, false, 1, vote(&order, "APPROVE")).await;
    assert_eq!(repeated.unwrap()["approvals"], 1);
    // A company with two users cannot send what needs two besides the creator.
    let two = World::pair().await;
    let missing = two.awaits("a", PERSON).await.unwrap_err();
    assert!(missing.contains("WLT-2153"), "{missing}");
    assert_eq!(two.one("SELECT count(*) FROM business.orders"), "0");
    // The creator does not count.
    let own = world.awaits("c", PERSON).await.unwrap();
    refused(
        decides(&world, false, 3, vote(&own, "APPROVE")).await,
        "WLT-2157",
    );
    assert_eq!(world.one("SELECT count(*) FROM business.vote"), "1");
}

// Verifies: BUS-020, BUS-022, BUS-029.
// Example: BUS-022/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_last_vote_hands_every_evidence_over_once() {
    let world = World::three().await;
    let order = world.awaits("a", &id("pty", "h")).await.unwrap();
    // Two at the same moment: one after the other, one release.
    let (one, two) = tokio::join!(
        decides(&world, false, 1, vote(&order, "APPROVE")),
        decides(&world, true, 2, vote(&order, "APPROVE"))
    );
    assert!(one.is_ok() && two.is_ok(), "{one:?} {two:?}");
    assert_eq!(world.order_state(&order), "executing");
    let released = world.others.said().engine.released.clone();
    assert_eq!(released.len(), 1);
    assert_eq!(released[0].1.len(), 2);
    let mut context = world.context();
    world.module.run_orders(&mut context).await.unwrap();
    assert_eq!(world.others.said().engine.released.len(), 1);
    refused(
        decides(&world, false, 3, vote(&order, "DECLINE")).await,
        "WLT-2154",
    );
    let mut context = world.context();
    let waiting = id("mov", "a");
    world
        .module
        .order_finished(&mut context, &waiting, "completed")
        .await
        .unwrap();
    assert_eq!(world.order_state(&order), "done");
}

// Verifies: BUS-022, BUS-024.
#[tokio::test(flavor = "multi_thread")]
async fn no_answer_leaves_the_order_and_a_refusal_declines_it() {
    let world = World::three().await;
    let order = world.awaits("a", &id("pty", "h")).await.unwrap();
    world.others.said().engine.silent = true;
    decides(&world, false, 1, vote(&order, "APPROVE"))
        .await
        .unwrap();
    let last = decides(&world, true, 2, vote(&order, "APPROVE")).await;
    assert_eq!(last.unwrap()["state"], "BUSINESS_ORDER_STATE_APPROVED");
    assert_eq!(world.order_state(&order), "approved");
    // Handed to the other part, it can no longer be taken back.
    let request = json!({ "orderId": order });
    refused(world.does("WithdrawOrder", 3, request).await, "WLT-2154");
    {
        let mut said = world.others.said();
        said.engine.silent = false;
        said.engine.refuses = true;
    }
    let mut context = world.context();
    world.module.run_orders(&mut context).await.unwrap();
    assert_eq!(world.order_state(&order), "declined");
}

// Verifies: BUS-024.
// Example: BUS-024/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_order_ends_by_time_decline_or_withdrawal_and_its_movement_is_cancelled() {
    let world = World::three().await;
    let creator = id("pty", "h");
    let late = world.awaits("a", &creator).await.unwrap();
    let declined = world.awaits("c", &creator).await.unwrap();
    let taken = world.awaits("d", &creator).await.unwrap();
    let done = decides(&world, false, 1, vote(&declined, "DECLINE")).await;
    assert_eq!(done.unwrap()["state"], "BUSINESS_ORDER_STATE_DECLINED");
    let request = json!({ "orderId": taken });
    world.does("WithdrawOrder", 2, request).await.unwrap();
    world.seed(&format!(
        "UPDATE business.orders SET expires_at = transaction_timestamp() WHERE id = '{late}';"
    ));
    refused(
        decides(&world, true, 3, vote(&late, "APPROVE")).await,
        "WLT-2154",
    );
    let mut context = world.context();
    world.module.run_orders(&mut context).await.unwrap();
    assert_eq!(world.order_state(&late), "expired");
    for (key, order) in [(4, &late), (5, &declined), (6, &taken)] {
        refused(
            decides(&world, true, key, vote(order, "APPROVE")).await,
            "WLT-2154",
        );
    }
    let said = world.others.said();
    assert_eq!(said.engine.cancelled.len(), 3);
    assert_eq!(said.engine.released.len(), 0);
}

// Verifies: BUS-012, BUS-019.
#[tokio::test(flavor = "multi_thread")]
async fn a_vote_needs_the_right_the_account_and_the_ceiling() {
    let world = World::three().await;
    let order = world.awaits("a", &id("pty", "h")).await.unwrap();
    let rights = |actions: &str, scope: &str, ceiling: &str| {
        format!(
            "UPDATE business.member SET rights = '[{{\"service\":\
             \"BUSINESS_RIGHT_SERVICE_PAYMENTS\",\"actions\":[{actions}],{scope}{ceiling}}}]' \
             WHERE party_id = '{PERSON}';"
        )
    };
    let all = "\"allAccounts\":true";
    let approve = "\"BUSINESS_ACTION_APPROVE\"";
    let other = format!("\"walletScope\":[\"{}\"]", id("wal", "c"));
    let low = ",\"maxAmount\":{\"currencyCode\":\"XAF\",\"minorUnits\":\"999\"}";
    let cases = [
        rights("\"BUSINESS_ACTION_VIEW\"", all, ""),
        rights(approve, &other, ""),
        rights(approve, all, low),
    ];
    for (key, statement) in cases.iter().enumerate() {
        world.seed(statement);
        let done = decides(
            &world,
            false,
            u32::try_from(key).unwrap(),
            vote(&order, "APPROVE"),
        )
        .await;
        refused(done, "WLT-2150");
    }
    assert_eq!(world.one("SELECT count(*) FROM business.vote"), "0");
    // Another company does not see it at all.
    let mut foreign = vote(&order, "APPROVE");
    foreign["orderId"] = json!(uuid(9));
    refused(decides(&world, true, 9, foreign).await, "WLT-0004");
    let mut stale = vote(&order, "APPROVE");
    stale["contentVersion"] = json!(2);
    refused(decides(&world, true, 10, stale).await, "WLT-2155");
}

// Verifies: BUS-012, BUS-020.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_cannot_write_a_vote_a_requirement_or_a_state() {
    let world = World::three().await;
    let order = world.awaits("a", &id("pty", "h")).await.unwrap();
    for statement in [
        "UPDATE business.orders SET state = 'approved'",
        "UPDATE business.orders SET requirement = '{}'",
        "DELETE FROM business.vote",
        "UPDATE business.rule_set SET rules = '[]'",
    ] {
        let done = world.as_module(statement).unwrap_err();
        assert!(done.contains("permission denied"), "{statement}: {done}");
    }
    // Past the rights, the guard of the table still counts the votes.
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'business.AddUser', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let forced = world.db.psql(
        "postgres",
        &[
            "BEGIN",
            cause,
            "UPDATE business.orders SET state = 'approved'",
            "COMMIT",
        ],
    );
    assert!(forced.unwrap_err().contains("approvals are missing"));
    assert_eq!(world.order_state(&order), "waiting");
    let released = world.one(&format!(
        "SELECT business.start_release('{order}', '2026-12-01') IS NULL"
    ));
    assert_eq!(released, "t");
}

// Verifies: BUS-003, BUS-008.
// Example: BUS-008/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_vote_of_a_suspended_user_no_longer_counts() {
    let world = World::three().await;
    world.seed(&member("a", &id("pty", "k"), "active", true));
    let order = world.awaits("a", &id("pty", "h")).await.unwrap();
    decides(&world, false, 1, vote(&order, "APPROVE"))
        .await
        .unwrap();
    let request = json!({ "partyId": PERSON });
    let ask = caller("SuspendUser")
        .another()
        .showing(&[Approval::Approve]);
    world.ask(&ask, "SuspendUser", 2, request).await.unwrap();
    assert_eq!(
        world.one("SELECT count(*) FROM business.vote WHERE NOT discarded"),
        "0"
    );
    let after = decides(&world, true, 3, vote(&order, "APPROVE")).await;
    assert_eq!(after.unwrap()["approvals"], 1);
    assert_eq!(world.order_state(&order), "waiting");
}
