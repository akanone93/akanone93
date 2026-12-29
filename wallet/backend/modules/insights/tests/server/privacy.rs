// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Consent, its end and the deletion that follows, with the attacks on both.

use insights::Consented;
use kit_contract::testing::{OTHER_PERSON, PERSON};
use kit_ids::ConsentId;

use crate::others::{NEXT_RECORD, RECORD, yes};
use crate::world::{World, a_result, no_consent, person};

const KEY: &str = "00000000-0000-4000-8000-000000000001";

fn record(text: &str) -> ConsentId {
    ConsentId::parse(text).unwrap()
}

const RESULTS: &str = "SELECT count(*) FROM insight.request";

// Verifies: INS-001, INS-003.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_takes_results_only_under_a_consent_that_holds() {
    let world = World::new().await;
    no_consent(world.as_module(&a_result(PERSON, 0, KEY)));
    let mut context = world.context();
    world
        .module
        .consent_given(&mut context, person())
        .await
        .unwrap();
    world.as_module(&a_result(PERSON, 0, KEY)).unwrap();
    // Another person, and a number that is not the current one.
    no_consent(world.as_module(&a_result(OTHER_PERSON, 0, KEY)));
    no_consent(world.as_module(&a_result(PERSON, 1, KEY)));
    // The status is not the role's to write.
    for statement in [
        "INSERT INTO insight.status (party_id, state, consent_no, consent_record_id)
         VALUES ('pty_01jv000000e00800000000000g', 'building', 0, 'cns_01jv000000e00800000000000a')",
        "UPDATE insight.status SET consent_no = 0",
        "DELETE FROM insight.request",
    ] {
        let said = world.as_module(statement).unwrap_err();
        assert!(said.contains("permission denied"), "{said}");
    }
}

// Verifies: INS-003.
// Example: INS-003/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_withdrawn_consent_deletes_every_result_and_says_so_once() {
    let world = World::new().await;
    let mut context = world.context();
    world
        .module
        .consent_given(&mut context, person())
        .await
        .unwrap();
    world.as_module(&a_result(PERSON, 0, KEY)).unwrap();
    for _ in 0..2 {
        world
            .module
            .consent_ended(&mut context, person(), Some(record(RECORD)))
            .await
            .unwrap();
    }
    assert_eq!(world.one(RESULTS), "0");
    assert_eq!(world.state(PERSON), "off");
    assert_eq!(world.events("resultsDeleted"), "1");
    // The number rose: what was calculated under the old consent is refused.
    no_consent(world.as_module(&a_result(PERSON, 0, KEY)));
    // An answer of consent that is older than the end does not begin again.
    world
        .module
        .consent_given(&mut context, person())
        .await
        .unwrap();
    assert_eq!(world.state(PERSON), "off");
    // A new consent starts clean, and a late notice about the old one changes nothing.
    world.others.said().consent = Some(yes(NEXT_RECORD));
    world
        .module
        .consent_given(&mut context, person())
        .await
        .unwrap();
    world.as_module(&a_result(PERSON, 1, KEY)).unwrap();
    world
        .module
        .consent_ended(&mut context, person(), Some(record(RECORD)))
        .await
        .unwrap();
    assert_eq!(world.state(PERSON), "building");
    assert_eq!(world.one(RESULTS), "1");
    // A closed party has no record: whatever is open ends.
    world
        .module
        .consent_ended(&mut context, person(), None)
        .await
        .unwrap();
    assert_eq!(world.one(RESULTS), "0");
}

// Verifies: INS-001, INS-003, INS-006.
#[tokio::test(flavor = "multi_thread")]
async fn the_sweep_deletes_on_a_no_and_never_on_silence() {
    let world = World::new().await;
    let mut context = world.context();
    world
        .module
        .consent_given(&mut context, person())
        .await
        .unwrap();
    world.as_module(&a_result(PERSON, 0, KEY)).unwrap();
    let guardian_gone = Consented::Yes {
        record: ConsentId::parse(RECORD).unwrap(),
        by_guardian: false,
    };
    // Silent, held, unknown age, a minor without a guardian: refused, not deleted.
    for (consent, minor) in [
        (None, Some(false)),
        (Some(Consented::Held), Some(false)),
        (Some(yes(RECORD)), None),
        (Some(guardian_gone), Some(true)),
    ] {
        world.others.said().consent = consent;
        world.others.said().minor = minor;
        let swept = world.module.sweep(&mut context, None, 10).await.unwrap();
        assert_eq!(swept.deleted, 0);
        assert_eq!(world.one(RESULTS), "1");
    }
    world.others.said().consent = Some(Consented::No);
    let swept = world.module.sweep(&mut context, None, 10).await.unwrap();
    assert_eq!((swept.deleted, swept.failed), (1, 0));
    assert_eq!(world.one(RESULTS), "0");
}

// Verifies: INS-006.
#[tokio::test(flavor = "multi_thread")]
async fn a_minor_begins_only_with_the_consent_of_a_guardian() {
    let world = World::new().await;
    let mut context = world.context();
    world.others.said().minor = Some(true);
    world
        .module
        .consent_given(&mut context, person())
        .await
        .unwrap();
    assert_eq!(world.state(PERSON), "none");
    world.others.said().consent = Some(Consented::Yes {
        record: ConsentId::parse(RECORD).unwrap(),
        by_guardian: true,
    });
    world
        .module
        .consent_given(&mut context, person())
        .await
        .unwrap();
    assert_eq!(world.state(PERSON), "building");
}

// Verifies: INS-004.
#[tokio::test(flavor = "multi_thread")]
async fn a_failing_deletion_stays_due_alerts_staff_near_its_time_and_is_resumed() {
    let world = World::new().await;
    let mut context = world.context();
    world
        .module
        .consent_given(&mut context, person())
        .await
        .unwrap();
    world.as_module(&a_result(PERSON, 0, KEY)).unwrap();
    world.one(
        "CREATE FUNCTION insight.fail() RETURNS trigger LANGUAGE plpgsql
         AS $$ BEGIN RAISE EXCEPTION 'broken'; END $$",
    );
    world.one(
        "CREATE TRIGGER fail BEFORE DELETE ON insight.request
         FOR EACH ROW EXECUTE FUNCTION insight.fail()",
    );
    let ended = world
        .module
        .consent_ended(&mut context, person(), Some(record(RECORD)))
        .await;
    assert!(ended.is_err());
    assert_eq!(world.state(PERSON), "erasing");
    let swept = world.module.sweep(&mut context, None, 10).await.unwrap();
    assert_eq!((swept.deleted, swept.failed), (0, 1));
    assert_eq!(world.others.said().alerts.len(), 0, "a day is left");
    // Nothing new begins while the deletion is due.
    world.others.said().consent = Some(yes(NEXT_RECORD));
    world
        .module
        .consent_given(&mut context, person())
        .await
        .unwrap();
    assert_eq!(world.state(PERSON), "erasing");
    world.one(
        "ALTER TABLE insight.status DISABLE TRIGGER USER;
         UPDATE insight.status SET erase_due_at = transaction_timestamp() + interval '1 hour';
         ALTER TABLE insight.status ENABLE TRIGGER USER",
    );
    world.module.sweep(&mut context, None, 10).await.unwrap();
    assert_eq!(world.others.said().alerts, vec![person()]);
    world.one("DROP TRIGGER fail ON insight.request");
    let swept = world.module.sweep(&mut context, None, 10).await.unwrap();
    assert_eq!(swept.deleted, 1);
    assert_eq!(world.state(PERSON), "off");
    assert_eq!(world.events("resultsDeleted"), "1");
}
