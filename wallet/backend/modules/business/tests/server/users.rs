// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The users of a company: what is refused, what happens once and what two at the
//! same time get.

use kit_contract::testing::{COMPANY, Less, OTHER_PERSON, PERSON};
use kit_contract::{Approval, Caller};
use kit_ids::RelationId;
use serde_json::{Value, json};

use crate::asking::{decision, of, party, refused, right, user};
use crate::world::{World, caller, company, id, member, of_kind, uuid, waiting};

// Verifies: BUS-005, BUS-009, BUS-002.
#[tokio::test(flavor = "multi_thread")]
async fn a_user_is_invited_by_two_and_one_change_waits_for_one_user() {
    let world = World::pair().await;
    let change = world.does("AddUser", 2, user("m")).await.unwrap();
    assert_eq!(world.users(), "2");
    // The proposer is not the second person, and one change waits for one user.
    let own = caller("DecideChange").showing(&[Approval::ApprovePlus]);
    let approve = decision(&change, "APPROVE");
    refused(
        world.ask(&own, "DecideChange", 3, approve).await,
        "WLT-2157",
    );
    refused(world.does("AddUser", 4, user("m")).await, "WLT-2158");
    let other_content = json!({ "changeId": change["changeId"], "contentHash": "cd".repeat(32),
        "decision": "BUSINESS_DECISION_APPROVE" });
    let second = caller("DecideChange")
        .another()
        .showing(&[Approval::ApprovePlus]);
    refused(
        world.ask(&second, "DecideChange", 5, other_content).await,
        "WLT-2155",
    );
    let done = world.second_approves(6, &change).await.unwrap();
    assert_eq!(done["state"], "BUSINESS_CHANGE_STATE_APPLIED");
    assert_eq!(world.state_of("a", &id("pty", "m")), "invited");
    refused(world.second_approves(7, &change).await, "WLT-2154");
}

// Verifies: BUS-005.
#[tokio::test(flavor = "multi_thread")]
async fn an_invitation_is_used_once_by_its_person_and_gives_no_access_before() {
    let world = World::empty().await;
    let others = id("pty", "w");
    world.seed(
        &(company("a", COMPANY, "team", &[&others]) + &member("a", PERSON, "invited", false)),
    );
    refused(world.does("ListChanges", 1, json!({})).await, "WLT-2150");
    refused(world.does("GetAccount", 2, json!({})).await, "WLT-2150");
    let stranger = caller("AcceptInvitation").another();
    let request = json!({ "accountId": id("biz", "a") });
    refused(
        world.ask(&stranger, "AcceptInvitation", 3, request).await,
        "WLT-2159",
    );
    let (first, second) = tokio::join!(world.accepts(4, "a"), world.accepts(4, "a"));
    assert_eq!(first, second);
    first.unwrap();
    assert_eq!(world.state_of("a", PERSON), "active");
    refused(world.accepts(5, "a").await, "WLT-2159");
    assert_eq!(world.others.said().relations.len(), 1);
    world.does("GetAccount", 6, json!({})).await.unwrap();
}

// Verifies: BUS-005.
#[tokio::test(flavor = "multi_thread")]
async fn an_ended_invitation_gives_nothing() {
    let world = World::empty().await;
    let others = id("pty", "w");
    world.seed(
        &(company("a", COMPANY, "team", &[&others])
            + &member("a", PERSON, "invited", false)
            + "UPDATE business.member SET invited_until = transaction_timestamp()
           WHERE state = 'invited';"),
    );
    refused(world.accepts(1, "a").await, "WLT-2159");
    let mut context = world.context();
    world.module.run_due(&mut context).await.unwrap();
    assert_eq!(world.state_of("a", PERSON), "expired");
    assert_eq!(world.others.said().relations.len(), 0);
}

// Verifies: BUS-006.
#[tokio::test(flavor = "multi_thread")]
async fn an_outside_accountant_only_views_and_exports() {
    let world = World::pair().await;
    let outside = |rights: Value, administer: bool| {
        json!({ "partyId": id("pty", "m"), "rights": [rights], "external": true,
            "administer": administer })
    };
    let cases = [
        outside(right("PAYMENTS", &["CREATE"]), false),
        outside(right("PAYMENTS", &["VIEW", "APPROVE"]), false),
        outside(right("PAYMENTS", &["VIEW"]), true),
    ];
    for (key, request) in cases.into_iter().enumerate() {
        let key = u32::try_from(key).unwrap() + 1;
        refused(world.does("AddUser", key, request).await, "WLT-2151");
    }
    let may = outside(right("STATEMENTS", &["VIEW", "EXPORT"]), false);
    world.does("AddUser", 9, may).await.unwrap();
}

// Verifies: BUS-002.
#[tokio::test(flavor = "multi_thread")]
async fn a_right_that_no_row_names_or_an_account_of_another_company_is_refused() {
    let world = World::pair().await;
    let add = |rights: Value| json!({ "partyId": id("pty", "m"), "rights": [rights] });
    let unnamed = add(right("POSITION", &["APPROVE"]));
    refused(world.does("AddUser", 1, unnamed).await, "WLT-0002");
    let foreign = add(json!({ "service": "BUSINESS_RIGHT_SERVICE_PAYMENTS",
        "actions": ["BUSINESS_ACTION_VIEW"], "walletScope": [id("wal", "g")] }));
    refused(world.does("AddUser", 2, foreign).await, "WLT-0004");
    let twice = json!({ "partyId": id("pty", "m"),
        "rights": [right("PAYMENTS", &["VIEW"]), right("PAYMENTS", &["CREATE"])] });
    refused(world.does("AddUser", 3, twice).await, "WLT-0002");
}

// Verifies: BUS-002, BUS-004.
#[tokio::test(flavor = "multi_thread")]
async fn only_an_active_user_with_the_right_acts_and_only_for_the_own_company() {
    let world = World::pair().await;
    world.seed(&company("k", &id("pty", "t"), "team", &[&id("pty", "w")]));
    let theirs = json!({ "accountId": id("biz", "k") });
    refused(
        world.does("GetAccount", 1, theirs.clone()).await,
        "WLT-0004",
    );
    refused(world.does("ListUsers", 2, theirs).await, "WLT-0004");
    let mine = world
        .does("ListUsers", 3, json!({}))
        .await
        .unwrap()
        .to_string();
    assert!(!mine.contains(&id("pty", "w")), "{mine}");
    let states = [
        ("suspended", "state = 'suspended'"),
        ("removed", "state = 'removed'"),
        (
            "invited",
            "state = 'invited', invited_until = transaction_timestamp() + interval '1 day'",
        ),
        ("expired", "state = 'expired'"),
    ];
    for (key, (state, set)) in states.into_iter().enumerate() {
        let key = u32::try_from(key).unwrap() * 3 + 10;
        world.seed(&format!(
            "UPDATE business.member SET {set} WHERE party_id = '{PERSON}';"
        ));
        refused(world.does("AddUser", key, user("m")).await, "WLT-2150");
        refused(
            world.does("ListUsers", key + 1, json!({})).await,
            "WLT-2150",
        );
        // One who has just been suspended learns only what a user could know.
        let code = if state == "suspended" {
            "WLT-0004"
        } else {
            "WLT-2150"
        };
        refused(world.does("SuspendUser", key + 2, of("z")).await, code);
    }
    // Without the right to manage, nothing of the team is read or changed.
    world.seed(&format!(
        "UPDATE business.member SET state = 'active', administer = false
         WHERE party_id = '{PERSON}';"
    ));
    refused(world.does("AddUser", 40, user("m")).await, "WLT-2150");
    refused(world.does("ListUsers", 41, json!({})).await, "WLT-2150");
    refused(world.does("SuspendUser", 42, of("z")).await, "WLT-2150");
    let other = json!({ "partyId": OTHER_PERSON });
    refused(world.does("RemoveUser", 43, other).await, "WLT-2150");
    // Raising the own rights is such a change.
    let own = json!({ "partyId": PERSON, "rights": [], "administer": true });
    refused(world.does("ChangeUser", 44, own).await, "WLT-2150");
    assert_eq!(world.one("SELECT count(*) FROM business.change"), "0");
}

// Verifies: BUS-002.
#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_or_no_answer_of_parties_is_never_a_yes() {
    let world = World::pair().await;
    world.others.said().refused = true;
    refused(world.does("AddUser", 1, user("m")).await, "WLT-0005");
    refused(world.does("ListUsers", 2, json!({})).await, "WLT-0005");
    world.others.said().refused = false;
    world.others.said().down = true;
    assert!(world.does("AddUser", 3, user("m")).await.is_err());
    assert!(world.does("GetAccount", 4, json!({})).await.is_err());
    assert_eq!(world.one("SELECT count(*) FROM business.change"), "0");
    world.others.said().down = false;
    world.does("AddUser", 5, user("m")).await.unwrap();
    assert_eq!(world.others.said().asked_codes.last(), Some(&"manage"));
}

// Verifies: BUS-009, BUS-003.
// Example: BUS-009/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_administrators_who_suspend_each_other_leave_one() {
    for _ in 0..3 {
        let world = World::pair().await;
        let (first, second) = tokio::join!(
            world.does("SuspendUser", 1, json!({ "partyId": OTHER_PERSON })),
            world.second("SuspendUser", 2, json!({ "partyId": PERSON })),
        );
        assert_eq!(first.is_ok(), second.is_err(), "{first:?} {second:?}");
        assert_eq!(first.and(second).unwrap_err(), "WLT-2152");
        assert_eq!(
            world.one(
                "SELECT count(*) FROM business.member
                WHERE state = 'active' AND administer"
            ),
            "1"
        );
    }
}

// Verifies: BUS-009, BUS-003.
#[tokio::test(flavor = "multi_thread")]
async fn the_last_administrator_does_not_go_also_when_two_go_at_once() {
    let world = World::empty().await;
    world.seed(&company("a", COMPANY, "team", &[PERSON, OTHER_PERSON]));
    let (first, second) = tokio::join!(
        world.does("RemoveUser", 1, json!({ "partyId": PERSON })),
        world.second("RemoveUser", 2, json!({ "partyId": OTHER_PERSON })),
    );
    assert_eq!(first.is_ok(), second.is_err(), "{first:?} {second:?}");
    assert_eq!(first.and(second).unwrap_err(), "WLT-2152");
    assert_eq!(
        world.one("SELECT count(*) FROM business.member WHERE state = 'active'"),
        "1"
    );
}

// Verifies: BUS-009.
#[tokio::test(flavor = "multi_thread")]
async fn no_change_takes_the_right_of_the_last_administrator() {
    let world = World::empty().await;
    world.seed(&company("a", COMPANY, "team", &[PERSON]));
    let own = json!({ "partyId": PERSON, "rights": [] });
    refused(world.does("ChangeUser", 1, own).await, "WLT-2152");
    let leave = json!({ "partyId": PERSON });
    refused(world.does("RemoveUser", 2, leave.clone()).await, "WLT-2152");
    refused(world.does("SuspendUser", 3, leave).await, "WLT-2152");
}

// Verifies: BUS-003, BUS-008.
#[tokio::test(flavor = "multi_thread")]
async fn one_administrator_ends_an_access_at_once_and_the_rest_follows() {
    let world = World::empty().await;
    world.seed(&company("a", COMPANY, "team", &[PERSON, OTHER_PERSON]));
    let relation = RelationId::parse(&id("rel", "a")).unwrap();
    let both = (party(PERSON), party(COMPANY));
    world
        .others
        .said()
        .relations
        .insert(both, (relation, vec!["view"]));
    world.seed(&format!(
        "UPDATE business.member SET relation_id = '{relation}' WHERE party_id = '{PERSON}';"
    ));
    let request = json!({ "partyId": OTHER_PERSON });
    world.does("SuspendUser", 1, request.clone()).await.unwrap();
    world.does("SuspendUser", 1, request).await.unwrap();
    refused(world.second("ListUsers", 2, json!({})).await, "WLT-2150");
    // The session is ended by the worker, and again until somebody answers.
    let mut context = world.context();
    let open = "SELECT count(*) FROM business.task WHERE NOT done";
    world.others.said().down = true;
    world.module.run_due(&mut context).await.unwrap();
    assert_eq!(world.one(open), "1");
    world.others.said().down = false;
    world.module.run_due(&mut context).await.unwrap();
    world.module.run_due(&mut context).await.unwrap();
    assert_eq!(
        world.others.said().sessions_ended,
        vec![party(OTHER_PERSON)]
    );
    assert_eq!(world.one(open), "0");
    // The own access is given up without a second person.
    world.seed("UPDATE business.member SET state = 'active';");
    let own = json!({ "partyId": PERSON });
    // Without company.manage the declaration keeps the operation closed.
    let without = caller("RemoveUser").without(Less::Right);
    refused(
        world.ask(&without, "RemoveUser", 3, own.clone()).await,
        "WLT-0005",
    );
    let gone = world.does("RemoveUser", 4, own).await.unwrap();
    assert_eq!(gone["state"], "BUSINESS_USER_STATE_REMOVED");
    world.module.run_due(&mut context).await.unwrap();
    assert_eq!(world.others.said().ended, vec![relation]);
}

// Verifies: BUS-007, BUS-005.
#[tokio::test(flavor = "multi_thread")]
async fn a_single_owner_waits_and_may_only_take_back() {
    let world = World::empty().await;
    world.seed(&company("a", COMPANY, "single_owner", &[PERSON]));
    let change = world.does("AddUser", 1, user("m")).await.unwrap();
    assert!(change["effectiveAt"].is_string(), "{change}");
    let own = caller("DecideChange").showing(&[Approval::ApprovePlus]);
    let approve = decision(&change, "APPROVE");
    refused(
        world.ask(&own, "DecideChange", 2, approve).await,
        "WLT-2150",
    );
    let mut context = world.context();
    world.module.run_due(&mut context).await.unwrap();
    assert_eq!(world.users(), "1", "the change did not wait");
    let back = json!({ "changeId": change["changeId"] });
    world.does("WithdrawChange", 3, back).await.unwrap();
    // A change whose time has come is carried out, once.
    world.seed(&format!(
        "INSERT INTO business.change (id, account_id, kind, item, payload, content_hash,
            proposer, state, asked_at, effective_at, cause_id)
         VALUES ('{}', '{}', 'user_add', '{}',
            '{{\"rights\":[],\"administer\":false,\"external\":false,\"invite_seconds\":86400}}',
            '{}', '{PERSON}', 'waiting', transaction_timestamp() - interval '2 days',
            transaction_timestamp() - interval '1 day', gen_random_uuid());",
        uuid(1),
        id("biz", "a"),
        id("pty", "m"),
        "ab".repeat(32)
    ));
    world.module.run_due(&mut context).await.unwrap();
    world.module.run_due(&mut context).await.unwrap();
    assert_eq!(world.state_of("a", &id("pty", "m")), "invited");
}

// Verifies: BUS-015. What a single owner asked for waits for the second person of the team.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_of_a_single_owner_needs_the_second_person_of_a_team() {
    let world = World::empty().await;
    world.seed(
        &(company("a", COMPANY, "team", &[PERSON]) + &member("a", OTHER_PERSON, "active", true)),
    );
    let hash = "ab".repeat(32);
    world.seed(&format!(
        "INSERT INTO business.change (id, account_id, kind, item, payload, content_hash,
            proposer, state, asked_at, effective_at, cause_id)
         VALUES ('{}', '{}', 'user_add', '{}',
            '{{\"rights\":[],\"administer\":false,\"external\":false,\"invite_seconds\":86400}}',
            '{hash}', '{PERSON}', 'waiting', transaction_timestamp() - interval '2 days',
            transaction_timestamp() - interval '1 day', gen_random_uuid());",
        uuid(1),
        id("biz", "a"),
        id("pty", "m"),
    ));
    let mut context = world.context();
    world.module.run_due(&mut context).await.unwrap();
    let open = "SELECT state || ' ' || (effective_at IS NULL) FROM business.change";
    assert_eq!(world.one(open), "waiting true");
    assert_eq!(world.users(), "2", "one person alone added a user");
    let own = world.as_module("UPDATE business.change SET state = 'applied'");
    assert!(own.unwrap_err().contains("42501"));
    world.module.run_due(&mut context).await.unwrap();
    assert_eq!(world.users(), "2");
}

// Verifies: BUS-007.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_approver_makes_a_team_and_a_suspension_does_not_undo_it() {
    let world = World::empty().await;
    world.seed(
        &(company("a", COMPANY, "single_owner", &[OTHER_PERSON])
            + &member("a", PERSON, "invited", true)),
    );
    world.accepts(1, "a").await.unwrap();
    assert_eq!(world.one("SELECT mode FROM business.account"), "team");
    let other = json!({ "partyId": OTHER_PERSON });
    world.does("SuspendUser", 2, other).await.unwrap();
    assert_eq!(world.one("SELECT mode FROM business.account"), "team");
}

// Verifies: BUS-007, BUS-009.
#[tokio::test(flavor = "multi_thread")]
async fn staff_suspend_alone_and_restore_and_reset_only_in_pairs() {
    let world = World::empty().await;
    world.seed(&company("a", COMPANY, "team", &[PERSON]));
    let status = |decision: &str| {
        json!({ "accountId": id("biz", "a"),
            "decision": format!("BUSINESS_ACCOUNT_DECISION_{decision}") })
    };
    let staff = of_kind("SetAccountStatus", Caller::Staff);
    world
        .ask(&staff, "SetAccountStatus", 1, status("SUSPEND"))
        .await
        .unwrap();
    refused(world.does("AddUser", 2, user("m")).await, "WLT-2150");
    refused(
        world
            .ask(&staff, "SetAccountStatus", 3, status("RESTORE"))
            .await,
        "WLT-0012",
    );
    // A restriction of the party is not lifted by staff here.
    let mut context = world.context();
    world.seed("UPDATE business.account SET suspended_by = 'party';");
    let two = staff.showing(&[Approval::FourEyes, Approval::Reason]);
    refused(
        world
            .ask(&two, "SetAccountStatus", 4, status("RESTORE"))
            .await,
        "WLT-0006",
    );
    let (module, organisation) = (&world.module, party(COMPANY));
    let state = "SELECT state FROM business.account";
    module
        .party_restricted(&mut context, organisation, false)
        .await
        .unwrap();
    assert_eq!(world.one(state), "active");
    module
        .party_restricted(&mut context, organisation, true)
        .await
        .unwrap();
    assert_eq!(world.one(state), "suspended");
    let reset = |account: &str| {
        json!({ "accountId": id("biz", account), "partyId": id("pty", "m"),
            "proofRef": id("nte", "a") })
    };
    let done = world
        .does("ResetAdministrator", 5, reset("a"))
        .await
        .unwrap();
    assert_eq!(done["state"], "BUSINESS_USER_STATE_INVITED");
    refused(
        world.does("ResetAdministrator", 6, reset("g")).await,
        "WLT-0004",
    );
}

// Verifies: BUS-008, BUS-009.
#[tokio::test(flavor = "multi_thread")]
async fn a_relation_that_ends_ends_the_access_and_without_an_administrator_the_company_stops() {
    let world = World::empty().await;
    let relation = RelationId::parse(&id("rel", "a")).unwrap();
    world.seed(
        &(company("a", COMPANY, "team", &[PERSON])
            + &format!("UPDATE business.member SET relation_id = '{relation}';")),
    );
    let mut context = world.context();
    for _ in 0..2 {
        world
            .module
            .relation_ended(&mut context, relation)
            .await
            .unwrap();
    }
    assert_eq!(world.state_of("a", PERSON), "removed");
    assert_eq!(
        world.one("SELECT state || ' ' || suspended_by FROM business.account"),
        "suspended administrators"
    );
}

// Verifies: BUS-008.
#[tokio::test(flavor = "multi_thread")]
async fn a_removal_by_two_takes_the_own_waiting_changes_along() {
    let world = World::pair().await;
    let k = id("pty", "k");
    world.seed(&(member("a", &k, "active", true) + &waiting(1, &k, &id("pty", "m"))));
    let change = world.does("RemoveUser", 1, of("k")).await.unwrap();
    assert_eq!(world.state_of("a", &k), "active");
    world.second_approves(2, &change).await.unwrap();
    assert_eq!(world.state_of("a", &k), "removed");
    let proposal = format!("SELECT state FROM business.change WHERE id = '{}'", uuid(1));
    assert_eq!(world.one(&proposal), "withdrawn");
}

// Verifies: BUS-003.
#[tokio::test(flavor = "multi_thread")]
async fn every_user_gives_up_the_own_access_and_nobody_elses() {
    let world = World::pair().await;
    let clerk = id("pty", "m");
    world.seed(&member("a", &clerk, "active", false));
    // Without the right to manage: the own access goes, that of another does not.
    world.seed(&format!(
        "UPDATE business.member SET administer = false, rights = '[]', external = true
         WHERE party_id = '{PERSON}';"
    ));
    let other = json!({ "partyId": clerk });
    refused(world.does("RemoveUser", 1, other).await, "WLT-2150");
    let own = json!({ "partyId": PERSON });
    // The only owner stays, also as a plain user and also as staff of the module writes.
    refused(world.does("RemoveUser", 2, own.clone()).await, "WLT-2152");
    let account = id("biz", "a");
    let gives = format!("SELECT business.give_up('{account}', '{PERSON}')");
    let said = world.as_module(&gives).unwrap();
    assert!(said.contains("LAST_ADMINISTRATOR"), "{said}");
    // An external and suspended user who is no owner leaves at once, with no second person.
    world.seed(&format!(
        "UPDATE business.member SET state = 'suspended', external = true, administer = false,
             rights = '[]' WHERE party_id = '{clerk}';
         UPDATE business.account SET owner_ids = ARRAY['{PERSON}', '{OTHER_PERSON}'];"
    ));
    let done = world.does("RemoveUser", 3, own.clone()).await.unwrap();
    assert_eq!(done["state"], "BUSINESS_USER_STATE_REMOVED");
    assert!(done.get("changeId").is_none_or(Value::is_null), "{done}");
    let again = world.does("RemoveUser", 3, own).await.unwrap();
    assert_eq!(done, again);
    assert_eq!(world.state_of("a", PERSON), "removed");
    assert_eq!(world.state_of("a", &clerk), "suspended");
}

// Verifies: BUS-003, BUS-008.
#[tokio::test(flavor = "multi_thread")]
async fn who_leaves_takes_the_substitutions_and_the_waiting_changes_along() {
    let world = World::pair().await;
    let clerk = id("pty", "m");
    let account = id("biz", "a");
    world.seed(&format!(
        "{}
         INSERT INTO business.substitution (account_id, from_party, to_party, from_date,
             to_date, cause_id)
         VALUES ('{account}', '{clerk}', '{OTHER_PERSON}', current_date - 1, current_date + 30,
             gen_random_uuid());",
        member("a", &clerk, "active", false)
    ));
    world.seed(&waiting(1, PERSON, OTHER_PERSON));
    world.seed("UPDATE business.change SET kind = 'user_change';");
    let own = json!({ "partyId": OTHER_PERSON });
    let gone = world.second("RemoveUser", 1, own).await.unwrap();
    assert_eq!(gone["state"], "BUSINESS_USER_STATE_REMOVED");
    let ended = "SELECT count(*) FROM business.substitution_end";
    assert_eq!(world.one(ended), "1");
    assert_eq!(world.one("SELECT state FROM business.change"), "withdrawn");
    // The module role cannot end a substitution by itself, nor bring one back.
    for write in [
        "INSERT INTO business.substitution_end (substitution_id)
         SELECT id FROM business.substitution",
        "DELETE FROM business.substitution_end",
    ] {
        let refusal = world.as_module(write).unwrap_err();
        assert!(refusal.contains("permission denied"), "{refusal}");
    }
}
