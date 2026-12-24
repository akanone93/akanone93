// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Whole runs: opening balances, repeats, stops and two jobs at once.

use migration::Progress;
use serde_json::json;

use crate::world::{APPROVER, FINANCE, PREPARER, World, money};

pub(crate) const PEOPLE: &str = "source_key,given_name,family_name,telephone,identity_type,identity_number,birth_date,address,level,evidence\n\
    p1,Ada,Stone,+1000001,card,A1,1990-01-02,\"1 High Road, East\",2,doc1\n\
    p2,Ben,Reed,+1000002,card,A2,1985-05-06,2 Low Road,2,\n";
pub(crate) const WALLETS: &str = "source_key,party_key,product,currency,state,opened_on\n\
    w1,p1,main,KWD,active,2020-01-01\n\
    w2,p2,main,XAF,active,2020-01-01\n\
    w3,p2,main,KWD,active,2020-01-01\n";
pub(crate) const BALANCES: &str = "source_key,wallet_key,currency,available,held,as_of\n\
    b1,w1,KWD,1134.560,100.000,2026-12-01\n\
    b2,w2,XAF,5000,0,2026-12-01\n\
    b3,w3,KWD,0.000,0.000,2026-12-01\n";
pub(crate) const FILES: [(&str, &str); 3] = [
    ("person", PEOPLE),
    ("wallet", WALLETS),
    ("opening_balance", BALANCES),
];

pub(crate) fn totals() -> [kit_money::Money; 2] {
    [money("KWD", 1_234_560), money("XAF", 5000)]
}

// Verifies: MIG-001, MIG-002, MIG-004, MIG-006, MIG-024, MIG-030, MIG-040, MIG-041, MIG-042,
// MIG-043, MIG-044, MIG-013.
// Example: MIG-040/a, MIG-013/a.
#[tokio::test]
async fn a_run_posts_each_opening_balance_once_and_a_repeat_changes_nothing() {
    let world = World::new().await;
    let run = world.approved(&FILES, &totals()).await;
    // Neither a check nor a trial writes anything anywhere.
    for fake in [&world.test, &world.copy, &world.live] {
        assert_eq!(fake.state.lock().unwrap().writes, 0);
    }
    world.live.state.lock().unwrap().safeguarded = totals().to_vec();
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    {
        let live = world.live.state.lock().unwrap();
        let mut posted: Vec<_> = live
            .journals
            .values()
            .map(|j| (j.1.minor_units(), j.2.minor_units()))
            .collect();
        posted.sort_unstable();
        assert_eq!(posted, [(5000, 0), (1_234_560, 100_000)]);
        // The level without evidence stays the lowest.
        assert_eq!(live.levels.len(), 1);
        assert_eq!(live.objects.len(), 5);
    }
    assert_eq!(world.test.state.lock().unwrap().writes, 0);
    assert_eq!(world.copy.state.lock().unwrap().writes, 0);
    let accept = json!({"runId": run});
    let unsigned = world.ask(APPROVER, "AcceptRun", accept.clone()).await;
    assert_eq!(unsigned, Err("WLT-2600".into()));
    assert!(world.sign(PREPARER, &run).await.is_err());
    world.sign(APPROVER, &run).await.unwrap();
    let one = world.sign(APPROVER, &run).await.unwrap();
    assert_eq!(one["run"]["signatures"], 1);
    assert_eq!(
        world.ask(APPROVER, "AcceptRun", accept.clone()).await,
        Err("WLT-2600".into())
    );
    world.sign(FINANCE, &run).await.unwrap();
    world.ok(APPROVER, "AcceptRun", accept).await;
    let id = kit_ids::MigrationRunId::parse(&run).unwrap();
    let rest = vec![money("XAF", 5000)];
    world.live.state.lock().unwrap().uncleared = rest.clone();
    let mut context = world.context();
    assert_eq!(world.module.finish(&mut context, id).await.unwrap(), rest);
    assert_eq!(world.shown(&run).await["state"], "accepted");
    world.live.state.lock().unwrap().uncleared = Vec::new();
    assert_eq!(world.module.finish(&mut context, id).await.unwrap(), []);
    assert_eq!(world.shown(&run).await["state"], "finished");

    let writes = world.live.state.lock().unwrap().writes;
    let again = world.approved(&FILES, &totals()).await;
    assert_eq!(world.execute(&again).await, Ok(Progress::Compared));
    assert_eq!(world.live.state.lock().unwrap().writes, writes);
    let shown = world.shown(&again).await;
    for count in shown["counts"].as_array().unwrap() {
        assert_eq!(count["skipped"], count["read"], "{count}");
    }
    // The same wallet with another balance is not posted again.
    let other = BALANCES.replace("b2,w2,XAF,5000", "b2,w2,XAF,6000");
    let files = [FILES[0], FILES[1], ("opening_balance", other.as_str())];
    let changed = world
        .approved(&files, &[totals()[0], money("XAF", 6000)])
        .await;
    world.live.state.lock().unwrap().safeguarded = vec![totals()[0], money("XAF", 6000)];
    assert_eq!(world.execute(&changed).await, Ok(Progress::Failed));
    assert_eq!(world.live.state.lock().unwrap().journals.len(), 2);
}

// Verifies: MIG-005, MIG-013, MIG-041.
// Example: MIG-041/a, MIG-005/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_stops_or_is_started_twice_has_one_effect() {
    let world = World::new().await;
    let first = world.approved(&FILES, &totals()).await;
    let second = world.approved(&[("person", PEOPLE)], &[]).await;
    {
        let mut live = world.live.state.lock().unwrap();
        live.safeguarded = totals().to_vec();
        live.lost = 1;
    }
    // The postings happen, their answer is lost: unknown is not a refusal.
    assert_eq!(world.execute(&first).await, Ok(Progress::Waiting));
    assert_eq!(world.shown(&first).await["state"], "running");
    let refused = world.execute(&second).await.unwrap_err();
    assert!(refused.contains("WLT-2602"), "{refused}");
    let (one, two) = tokio::join!(world.execute(&first), world.execute(&first));
    assert!(one.is_ok() || two.is_ok(), "{one:?} {two:?}");
    assert_eq!(world.shown(&first).await["state"], "compared");
    let live = world.live.state.lock().unwrap();
    assert_eq!(live.journals.len(), 2);
    assert_eq!(live.objects.len(), 5);
}

// Verifies: MIG-042.
// Example: MIG-042/a.
#[tokio::test]
async fn totals_that_differ_by_the_last_unit_fail_the_run() {
    let world = World::new().await;
    let run = world.approved(&FILES, &totals()).await;
    world.live.state.lock().unwrap().safeguarded = vec![totals()[0], money("XAF", 4999)];
    assert_eq!(world.execute(&run).await, Ok(Progress::Failed));
    assert_eq!(world.shown(&run).await["state"], "failed");
    let accept = world
        .ask(APPROVER, "AcceptRun", json!({"runId": run}))
        .await;
    assert_eq!(accept, Err("WLT-2607".into()));
}
