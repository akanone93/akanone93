// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rules, own values and substitutes: what needs a second administrator, what reaches the
//! guard, and what becomes of orders that wait.

use kit_contract::Approval;
use kit_contract::testing::PERSON;
use serde_json::{Value, json};

use crate::asking::{decision, refused};
use crate::orders::vote;
use crate::world::{World, caller, id};

fn rule(total: u32) -> Value {
    json!({ "version": 1, "requiredTotal": total, "newSupplier": "BUSINESS_CHOICE_ANY",
        "file": "BUSINESS_CHOICE_ANY" })
}

impl World {
    /// `PERSON` proposes; the change.
    async fn proposes(&self, name: &str, key: u32, request: Value) -> Result<Value, String> {
        let ask = caller(name).showing(&[Approval::ApprovePlus]);
        self.ask(&ask, name, key, request).await
    }

    fn total(&self) -> String {
        self.one("SELECT requirement ->> 'total' FROM business.orders")
    }
}

// Verifies: BUS-010, BUS-015, BUS-021.
#[tokio::test(flavor = "multi_thread")]
async fn a_stricter_rule_needs_two_administrators_and_returns_waiting_orders() {
    let world = World::three().await;
    world.seed(&crate::world::member("a", &id("pty", "k"), "active", true));
    let order = world.awaits("a", &id("pty", "h")).await.unwrap();
    let change = world
        .proposes("SetRules", 1, json!({ "rules": [rule(3)] }))
        .await
        .unwrap();
    refused(
        world
            .proposes("DecideChange", 2, decision(&change, "APPROVE"))
            .await,
        "WLT-2157",
    );
    assert_eq!(world.others.said().engine.rules.len(), 0);
    // The guard does not take it: the old version stays.
    world.others.said().engine.refuses = true;
    assert!(world.second_approves(3, &change).await.is_err());
    assert_eq!(world.one("SELECT count(*) FROM business.rule_set"), "0");
    world.others.said().engine.refuses = false;
    world.others.said().engine.silent = true;
    assert!(world.second_approves(4, &change).await.is_err());
    assert_eq!(world.one("SELECT count(*) FROM business.rule_set"), "0");
    world.others.said().engine.silent = false;
    let done = world.second_approves(5, &change).await.unwrap();
    assert_eq!(done["state"], "BUSINESS_CHANGE_STATE_APPLIED");
    assert_eq!(world.order_state(&order), "draft");
    // Sent again, it asks for what the rule asks for.
    world.awaits("a", &id("pty", "h")).await.unwrap();
    assert_eq!(world.total(), "3");
    // A weaker rule does not reach an order that already waits.
    let weaker = world
        .proposes("SetRules", 6, json!({ "rules": [rule(1)] }))
        .await
        .unwrap();
    world.second_approves(7, &weaker).await.unwrap();
    assert_eq!(world.order_state(&order), "waiting");
    assert_eq!(world.total(), "3");
}

// Verifies: BUS-010.
// Example: BUS-010/a.
#[tokio::test(flavor = "multi_thread")]
async fn matching_rules_are_combined_by_maximum() {
    let world = World::three().await;
    let rules = r#"[{"requiredTotal":2,"requiredA":1,"requiredB":0,
        "amountFrom":{"currencyCode":"XAF","minorUnits":"100001"}},
        {"requiredTotal":1,"requiredA":0,"requiredB":1,"newSupplier":"BUSINESS_CHOICE_YES"}]"#;
    let asked = |amount: u32, new: bool| {
        world.one(&format!(
            "SELECT business.combine('{rules}', 'payment_send', 'wal_x', {amount}, 'XAF', \
             {new}, false)"
        ))
    };
    let both: Value = serde_json::from_str(&asked(250_000, true)).unwrap();
    assert_eq!(
        both,
        json!({ "total": 2, "groupA": 1, "groupB": 1, "fixedOrder": false })
    );
    // No rule matches: two of any group.
    let none: Value = serde_json::from_str(&asked(500, false)).unwrap();
    assert_eq!(none["total"], 2);
}

// Verifies: BUS-016.
#[tokio::test(flavor = "multi_thread")]
async fn a_value_that_loosens_is_a_change_of_two() {
    let world = World::three().await;
    let options = |value: &str| json!({ "options": [{ "key": "business.approvalLifetime", "value": value }] });
    world.does("SetOptions", 1, options("7200")).await.unwrap();
    assert_eq!(world.one("SELECT value FROM business.option"), "7200");
    // Longer than now loosens, and needs more than a light approval.
    refused(
        world.does("SetOptions", 2, options("9000")).await,
        "WLT-0012",
    );
    let asked = world.proposes("SetOptions", 3, options("9000")).await;
    assert!(asked.unwrap()["changeId"].is_string());
    assert_eq!(world.one("SELECT value FROM business.option"), "7200");
    // Beyond the value of the institution nothing is taken.
    for (key, value) in [(4, "172800"), (5, "0")] {
        assert!(
            world
                .proposes("SetOptions", key, options(value))
                .await
                .is_err()
        );
    }
    let written = world.as_module("UPDATE business.option SET value = 999999");
    assert!(written.unwrap_err().contains("permission denied"));
}

// Verifies: BUS-011, BUS-014.
#[tokio::test(flavor = "multi_thread")]
async fn a_substitute_fills_one_seat_within_the_dates_and_never_two() {
    let world = World::three().await;
    world.seed(&crate::world::member("a", &id("pty", "k"), "active", true));
    let request = json!({ "fromParty": id("pty", "k"), "toParty": PERSON,
        "fromDate": "2020-01-01", "toDate": "2099-01-01" });
    let change = world.proposes("SetSubstitute", 1, request).await.unwrap();
    world.second_approves(2, &change).await.unwrap();
    let order = world.awaits("a", &id("pty", "h")).await.unwrap();
    let ask = caller("DecideApproval");
    let declined = world
        .ask(&ask, "DecideApproval", 3, vote(&order, "DECLINE"))
        .await;
    assert!(declined.is_ok(), "{declined:?}");
    assert_eq!(
        world.one("SELECT seat = party_id FROM business.vote"),
        "t",
        "the own seat first"
    );
    let second = world.awaits("c", &id("pty", "h")).await.unwrap();
    world.seed(&format!(
        "INSERT INTO business.vote (order_id, content_version, party_id, seat, decision,
            approval_id, content_hash, cause_id)
         VALUES ('{second}', 1, '{PERSON}', '{PERSON}', 'approved',
            'apr_01jv000000e00800000000000a', '{}', gen_random_uuid());",
        "0".repeat(64)
    ));
    // One person, one vote: not a second time in the place of the absent one.
    let again = world
        .ask(&ask, "DecideApproval", 4, vote(&second, "DECLINE"))
        .await;
    refused(again, "WLT-2154");
}

// Verifies: BUS-014.
#[tokio::test(flavor = "multi_thread")]
async fn a_substitute_counts_with_the_ceiling_of_the_absent_person_only_within_the_dates() {
    let world = World::three().await;
    world.seed(&crate::world::member("a", &id("pty", "k"), "active", true));
    let order = world.awaits("a", &id("pty", "h")).await.unwrap();
    // The own ceiling is below the amount.
    world.seed(&format!(
        "UPDATE business.member SET rights = jsonb_set(rights, '{{0,maxAmount}}',
            '{{\"currencyCode\":\"XAF\",\"minorUnits\":\"10\"}}') WHERE party_id = '{PERSON}';
         INSERT INTO business.substitution (account_id, from_party, to_party, from_date,
            to_date, cause_id)
         VALUES ('{}', '{}', '{PERSON}', '2020-01-01', '2020-01-02', gen_random_uuid());",
        id("biz", "a"),
        id("pty", "k")
    ));
    let ask = caller("DecideApproval");
    let outside = world
        .ask(&ask, "DecideApproval", 1, vote(&order, "DECLINE"))
        .await;
    refused(outside, "WLT-2150");
    world.seed("UPDATE business.substitution SET to_date = '2099-01-01';");
    let within = world
        .ask(&ask, "DecideApproval", 2, vote(&order, "DECLINE"))
        .await;
    assert!(within.is_ok(), "{within:?}");
    assert_eq!(
        world.one("SELECT seat FROM business.vote"),
        id("pty", "k"),
        "in the place of the absent person"
    );
}

// Verifies: BUS-016.
#[tokio::test(flavor = "multi_thread")]
async fn a_company_reminds_by_its_own_plan_within_the_bounds() {
    let (world, _, _) = crate::debits_world::charging().await;
    world.seed("UPDATE business.collection SET due_date = business.today() - 2;");
    let plan =
        |value: &str| json!({ "options": [{ "key": "business.reminderPlan", "value": value }] });
    let wrong = ["0-2", "2-2", "3-2", "1-2-3-4-5-6", "366", "x", "1-"];
    for (key, value) in (1_u32..).zip(wrong) {
        refused(world.does("SetOptions", key, plan(value)).await, "WLT-0002");
    }
    let limit = json!({ "options": [{ "key": "business.technicalDailyLimit", "value": "1" }] });
    refused(world.does("SetOptions", 20, limit).await, "WLT-0002");
    let reminders = "SELECT count(*) FROM business.notice WHERE kind = 'reminder'";
    let remind = async || {
        let mut context = world.context();
        world.module.remind_due(&mut context).await.unwrap();
    };
    // The plan of the institution begins on the third day.
    remind().await;
    assert_eq!(world.one(reminders), "0");
    let none = world.does("SetOptions", 21, plan("none")).await.unwrap();
    assert_eq!(none["options"][0]["value"], "none");
    remind().await;
    assert_eq!(world.one(reminders), "0");
    let own = world.does("SetOptions", 22, plan("1-2-365")).await.unwrap();
    assert_eq!(own["options"][0]["value"], "1-2-365");
    // One reminder a day, also when two days of the plan have passed.
    remind().await;
    remind().await;
    assert_eq!(world.one(reminders), "3");
    // The database holds the form, also against the role of the module.
    let account = id("biz", "a");
    for bad in ["2002", "-1", "366", "1000000"] {
        let write = format!(
            "SELECT business.tighten('{account}', '{PERSON}',
                 '{{\"business.reminderPlan\": \"{bad}\"}}', '{{}}')"
        );
        let refusal = world.as_module(&write).unwrap_err();
        assert!(refusal.contains("option_plan"), "{bad}: {refusal}");
    }
}
