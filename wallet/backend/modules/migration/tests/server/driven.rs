// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The queue of staff, the history of a wallet, savings and points, and the one function that
//! a program calls.

use std::sync::atomic::Ordering;

use migration::Progress;
use serde_json::json;

use crate::flow::{FILES, PEOPLE, totals};
use crate::owners::candidate;
use crate::world::{APPROVER, FINANCE, PREPARER, World, money};

const PARTY: &str = "pty_01m8qedc00e008000000000001";

// Verifies: MIG-021, MIG-025, MIG-045.
// Example: MIG-021/a.
#[tokio::test]
async fn weak_matches_and_bad_balances_stand_in_the_queue_until_decided() {
    let world = World::new().await;
    let balances = "source_key,wallet_key,currency,available,held,as_of\n\
        b1,w1,KWD,-1.000,0,2026-12-01\nb2,w2,XAF,,0,2026-12-01\n";
    let files = [FILES[0], FILES[1], ("opening_balance", balances)];
    // A trial raises nothing: only a live run speaks to staff.
    world.checked("test", &files, &[]).await;
    let mut context = world.context();
    world.module.drive(&mut context).await.unwrap();
    assert_eq!(world.desk.reasons(), Vec::<String>::new());
    world
        .live
        .holds("1000001", candidate(PARTY, false, true, false));
    world.desk.down.store(true, Ordering::SeqCst);
    let run = world.checked("live", &files, &[]).await;
    world.module.drive(&mut context).await.unwrap();
    world.desk.down.store(false, Ordering::SeqCst);
    world.module.drive(&mut context).await.unwrap();
    assert_eq!(
        world.desk.reasons(),
        ["negative_balance", "telephone_held", "unknown_balance"]
    );
    let list = world
        .ok(APPROVER, "ListMatches", json!({"runId": run}))
        .await;
    let decide = json!({"matchId": list["matches"][0]["matchId"], "decision": "create"});
    world.ok(APPROVER, "DecideMatch", decide).await;
    world.module.drive(&mut context).await.unwrap();
    assert_eq!(
        world.desk.reasons(),
        ["negative_balance", "unknown_balance"]
    );
}

// Verifies: MIG-037.
#[tokio::test]
async fn a_history_that_does_not_reach_back_is_refused() {
    let world = World::new().await;
    let history = "source_key,wallet_key,time,type_text,currency,amount,direction,\
        counterparty_masked,old_reference\nh1,w1,2026-09-01,payment,KWD,2.000,out,A.,r1\n";
    let files = [FILES[0], FILES[1], ("history", history)];
    let run = world.checked("test", &files, &[]).await;
    assert_eq!(world.shown(&run).await["state"], "prepared");
}

// Verifies: MIG-038.
#[tokio::test]
async fn savings_and_points_that_differ_from_the_control_sums_stop_the_run() {
    let world = World::new().await;
    let savings = "source_key,party_key,kind,currency,amount,start,maturity,terms\n\
        s1,p1,fixed,KWD,10.000,2026-01-01,2027-01-01,four percent\n";
    let points = "source_key,party_key,balance,expiry\nq1,p1,40,2027-06-01\n";
    let files = [("person", PEOPLE), ("savings", savings), ("points", points)];
    for wrong in [
        json!({}),
        json!({"pointsTotal": "40"}),
        json!({"pointsTotal": "41", "savingsTotals": [{"currencyCode": "KWD", "minorUnits": "10000"}]}),
    ] {
        *world.controls.lock().unwrap() = wrong;
        let run = world.checked("test", &files, &[]).await;
        let asked = world
            .ask(PREPARER, "StartTrial", json!({"runId": run}))
            .await;
        assert_eq!(asked, Err("WLT-2607".into()));
    }
    *world.controls.lock().unwrap() = json!({"pointsTotal": "40",
        "savingsTotals": [{"currencyCode": "KWD", "minorUnits": "10000"}]});
    // An owner that takes less than the file holds fails the run.
    world.live.state.lock().unwrap().refuses = vec!["points"];
    let run = world.approved(&files, &[]).await;
    assert_eq!(world.execute(&run).await, Ok(Progress::Failed));
}

// Verifies: MIG-013, MIG-016, MIG-044.
#[tokio::test(flavor = "multi_thread")]
async fn two_programs_drive_a_run_to_its_end_and_the_rest_is_reported() {
    let world = World::new().await;
    let run = world.approved(&FILES, &totals()).await;
    world.live.state.lock().unwrap().safeguarded = totals().to_vec();
    let (mut one, mut two) = (world.context(), world.context());
    let (a, b) = tokio::join!(world.module.drive(&mut one), world.module.drive(&mut two));
    assert!(a.is_ok() || b.is_ok(), "{a:?} {b:?}");
    world.module.drive(&mut one).await.unwrap();
    assert_eq!(world.shown(&run).await["state"], "compared");
    assert_eq!(world.live.state.lock().unwrap().journals.len(), 2);
    world.sign(APPROVER, &run).await.unwrap();
    world.sign(FINANCE, &run).await.unwrap();
    world.ok(APPROVER, "AcceptRun", json!({"runId": run})).await;
    world.live.state.lock().unwrap().uncleared = vec![money("XAF", 1)];
    let driven = world.module.drive(&mut one).await.unwrap();
    assert_eq!(driven.rests[0].1, [money("XAF", 1)]);
    assert_eq!(world.desk.reasons(), ["money_in_transit"]);
    world.live.state.lock().unwrap().uncleared = Vec::new();
    let (a, b) = tokio::join!(world.module.drive(&mut one), world.module.drive(&mut two));
    assert!(a.is_ok() && b.is_ok(), "{a:?} {b:?}");
    world.module.drive(&mut one).await.unwrap();
    assert_eq!(world.shown(&run).await["state"], "finished");
    assert_eq!(world.desk.reasons(), Vec::<String>::new());
    let finished = "SELECT count(*) FROM migration.kit_outbox WHERE subject = \
        (SELECT subject FROM migration.kit_outbox LIMIT 1)";
    assert_ne!(world.db.ask(finished), "0");
}
