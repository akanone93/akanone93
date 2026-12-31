// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Giving, checking and withdrawing: refusals, repeats and races first.

use consent::op;
use kit_contract::Caller;
use kit_contract::testing::{OTHER_PERSON, PERSON};
use serde_json::json;

use crate::world::{MINOR, PARTNER, World, call, code, partner};

macro_rules! give {
    ($world:expr, $request:expr) => {
        call!(
            $world,
            give,
            op::Give,
            $world.as_(Caller::Customer),
            $request
        )
    };
}

#[tokio::test(flavor = "multi_thread")]
async fn what_nobody_agreed_to_is_refused() {
    let world = World::new().await;
    let share = || partner(PERSON, &["balance"]);
    // Verifies: CNS-009.
    assert!(
        !world
            .check(PERSON, "PARTNER_SHARE", Some(PARTNER), "balance")
            .await
    );

    // Verifies: CNS-003.
    // Example: CNS-003/a.
    let mut old = share();
    old["textVersion"] = "3".into();
    assert!(code(&give!(world, old)).contains("WLT-1501"));
    let mut other_text = share();
    other_text["textId"] = "marketing".into();
    assert!(code(&give!(world, other_text)).contains("WLT-0002"));

    // Verifies: CNS-002.
    let mut other = share();
    other["partyId"] = OTHER_PERSON.into();
    assert!(code(&give!(world, other)).contains("WLT-1510"));

    // Verifies: CNS-073.
    let mut system = partner(MINOR, &["balance"]);
    let alone = call!(
        world,
        give,
        op::Give,
        world.as_(Caller::System),
        system.clone()
    );
    assert!(code(&alone).contains("WLT-1508"));
    system["partyId"] = OTHER_PERSON.into();

    // Verifies: CNS-007.
    let mut agent = share();
    agent["method"] = "CONSENT_METHOD_TICK".into();
    agent["agentId"] = "agt_01m8qedc00e008000000000001".into();
    let alone = call!(world, give, op::Give, world.as_(Caller::Agent), agent);
    assert!(code(&alone).contains("WLT-1502"));

    // Verifies: CNS-006.
    let mut approval = share();
    approval["method"] = "CONSENT_METHOD_APPROVAL".into();
    assert!(code(&give!(world, approval)).contains("WLT-0012"));
    assert_eq!(world.db.ask("SELECT count(*) FROM consent.record"), "0");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_consent_counts_until_it_is_withdrawn() {
    let world = World::new().await;
    let share = partner(PERSON, &["balance"]);
    // Two devices at the same moment (CNS-011).
    // Verifies: CNS-011.
    // Example: CNS-011/a.
    let wider = partner(PERSON, &["balance", "movements"]);
    let (first, second) = tokio::join!(async { give!(world, share.clone()) }, async {
        give!(world, wider.clone())
    },);
    assert_eq!(
        (code(&first), code(&second)),
        (String::new(), String::new())
    );
    let states = "SELECT string_agg(state, ',' ORDER BY state) FROM consent.record";
    assert_eq!(world.db.ask(states), "given,replaced");
    let kept = give!(world, wider.clone()).unwrap().record;
    let again = give!(world, wider).unwrap().record;
    assert_eq!(kept.id, again.id);

    // Verifies: CNS-008.
    assert!(
        world
            .check(PERSON, "PARTNER_SHARE", Some(PARTNER), "balance")
            .await
    );
    assert!(
        !world
            .check(PERSON, "PARTNER_SHARE", Some(PARTNER), "sms")
            .await
    );
    assert!(
        !world
            .check(OTHER_PERSON, "PARTNER_SHARE", Some(PARTNER), "balance")
            .await
    );
    assert!(!world.check(PERSON, "INSIGHTS", None, "balance").await);

    let id = json!({"recordId": kept.id.to_string()});
    // Somebody else's record does not exist for this person.
    // Verifies: CNS-020.
    let other = kit_contract::testing::Ask::new(
        <op::Withdraw as kit_contract::Declared>::OPERATION,
        Caller::Customer,
    )
    .unwrap()
    .another();
    let stolen = call!(world, withdraw, op::Withdraw, world.by(&other), id.clone());
    assert!(code(&stolen).contains("WLT-1510"));

    // Verifies: CNS-021.
    // Example: CNS-021/a.
    let done = call!(
        world,
        withdraw,
        op::Withdraw,
        world.as_(Caller::Customer),
        id.clone()
    );
    assert_eq!(code(&done), "");
    assert!(
        !world
            .check(PERSON, "PARTNER_SHARE", Some(PARTNER), "balance")
            .await
    );

    // Verifies: CNS-023.
    let used = json!({"recordId": kept.id.to_string(), "usedAt": "2026-01-01T00:00:00.000Z"});
    let report = call!(
        world,
        report_use,
        op::ReportUse,
        world.as_(Caller::System),
        used
    );
    assert!(!report.unwrap().allowed);
    assert_eq!(
        world.db.ask("SELECT count(*) FROM consent.use_attempt"),
        "1"
    );
    let notices = "SELECT count(*) FROM consent.kit_jobs WHERE name = 'consent.TellReceiver'";
    assert_eq!(world.db.ask(notices), "1");
}

#[tokio::test]
async fn terms_are_not_withdrawn_and_a_passed_date_counts() {
    let world = World::new().await;
    let terms = json!({"partyId": PERSON, "purpose": "CONSENT_PURPOSE_TERMS", "textId": "terms",
        "textVersion": "4", "language": "en", "method": "CONSENT_METHOD_TICK",
        "proofRef": "screen-1", "scope": []});
    let record = give!(world, terms).unwrap().record;
    // Verifies: CNS-001.
    let id = json!({"recordId": record.id.to_string()});
    let gone = call!(
        world,
        withdraw,
        op::Withdraw,
        world.as_(Caller::Customer),
        id
    );
    assert!(code(&gone).contains("WLT-1500"));
    assert!(world.check(PERSON, "TERMS", None, "").await);

    // Verifies: CNS-031.
    // Example: CNS-031/a.
    let must = json!({"textId": "terms", "textVersion": "5",
        "purpose": "CONSENT_PURPOSE_TERMS", "mode": "CONSENT_TERMS_MODE_MUST_ACCEPT",
        "effectiveFrom": "2026-01-01T00:00:00.000Z", "acceptBy": "2026-01-02T00:00:00.000Z"});
    published(&world, must).await;
    assert!(!world.check(PERSON, "TERMS", None, "").await);
    // Whoever has accepted the version after it needs no text that is no longer in force.
    let newer = json!({"textId": "terms", "textVersion": "4", "purpose": "CONSENT_PURPOSE_TERMS",
        "mode": "CONSENT_TERMS_MODE_NOTICE", "effectiveFrom": "2026-02-01T00:00:00.000Z"});
    published(&world, newer).await;
    assert!(world.check(PERSON, "TERMS", None, "").await);
    let mine = crate::world::request::<op::List>(json!({"partyId": PERSON}));
    let mut context = world.context();
    let own = world.as_(Caller::Customer);
    let listed = consent::ConsentApi::list(&world.module, &mut context, &own, mine);
    let listed = listed.await.unwrap();
    assert!(listed.pending_terms.is_empty(), "{listed:?}");
}

async fn published(world: &World, terms: serde_json::Value) {
    let terms = <consent::ConsentTermsRequirement as kit_contract::Wire>::accept(terms).unwrap();
    let mut context = world.context();
    let module = world.module.clone();
    let done: Result<(), crate::world::Failed> = context
        .transaction_boxed(kit_db::Cause::operation("consent.Test"), |tx| {
            let (module, terms) = (&module, &terms);
            Box::pin(async move {
                module.publish_terms(tx, terms).await.unwrap();
                Ok(())
            })
        })
        .await;
    done.unwrap();
}

#[tokio::test]
async fn the_role_of_the_module_cannot_change_what_a_record_says() {
    let world = World::new().await;
    give!(world, partner(PERSON, &["balance"])).unwrap();
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'consent.Give', \
         '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    // Verifies: CNS-002.
    for statement in [
        "UPDATE consent.record SET scope = '{balance,sms}'",
        "UPDATE consent.record SET party_id = 'pty_01jv000000e00800000000000g'",
        "UPDATE consent.record SET state = 'withdrawn'",
        "DELETE FROM consent.record",
        "INSERT INTO consent.answer (caller, operation, key, content, answer) VALUES \
         ('a', 'Give', gen_random_uuid(), sha256('a'), 'x')",
    ] {
        let role = "SET LOCAL ROLE consent_write";
        let refused = world
            .db
            .psql("postgres", &["BEGIN", cause, role, statement, "COMMIT"]);
        assert!(refused.is_err(), "{statement}");
    }
    assert_eq!(
        world
            .db
            .ask("SELECT state || scope::text FROM consent.record"),
        "given{balance}"
    );
}
