// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is refused: trials, files, lines, matches and writes past the module.

use migration::Progress;
use serde_json::{Value, json};

use crate::flow::{BALANCES, FILES, PEOPLE, WALLETS, totals};
use crate::owners::candidate;
use crate::world::{APPROVER, FINANCE, PREPARER, World, money, part};

// Verifies: MIG-002, MIG-004.
// Example: MIG-002/a.
#[tokio::test]
async fn a_live_run_needs_both_trials_of_the_same_files_and_a_second_person() {
    let world = World::new().await;
    let trial = world.checked("test", &FILES, &totals()).await;
    world
        .ok(PREPARER, "StartTrial", json!({"runId": trial}))
        .await;
    let live = world.checked("live", &FILES, &totals()).await;
    let id = json!({"runId": live});
    let asked = world.ask(PREPARER, "StartTrial", id.clone()).await;
    assert_eq!(asked, Err("WLT-2601".into()));
    let copy = world.checked("live_copy", &FILES, &totals()).await;
    world
        .ok(PREPARER, "StartTrial", json!({"runId": copy}))
        .await;
    world.ok(PREPARER, "StartTrial", id.clone()).await;
    // A replaced file takes the run back, and its trials no longer count.
    let other = PEOPLE.replace("Ada", "Eve");
    world.upload(&live, "person", &other).await.unwrap();
    assert_eq!(world.shown(&live).await["state"], "prepared");
    world.ok(PREPARER, "CheckRun", id.clone()).await;
    let asked = world.ask(PREPARER, "StartTrial", id.clone()).await;
    assert_eq!(asked, Err("WLT-2601".into()));
    let report = world
        .ok(APPROVER, "GetQualityReport", json!({"runId": trial}))
        .await;
    let request = json!({"runId": trial, "reportHash": report["reportHash"]});
    assert!(world.ask(PREPARER, "ApproveRun", request).await.is_err());
    // Totals that do not add up stop the trial.
    let wrong = world
        .checked("test", &FILES, &[money("KWD", 1), totals()[1]])
        .await;
    let asked = world
        .ask(PREPARER, "StartTrial", json!({"runId": wrong}))
        .await;
    assert_eq!(asked, Err("WLT-2607".into()));
}

fn reasons(lines: &Value) -> Vec<String> {
    let all = lines["lines"].as_array().unwrap().iter();
    all.map(|l| {
        let text = |name: &str| l[name].as_str().unwrap_or_default().to_owned();
        format!(
            "{}:{}:{}:{}",
            text("objectType"),
            l["line"],
            text("field"),
            text("reason")
        )
    })
    .collect()
}

// Verifies: MIG-010, MIG-011, MIG-012, MIG-015, MIG-031, MIG-036, MIG-045.
// Example: MIG-012/a.
#[tokio::test]
async fn each_wrong_line_is_reported_without_its_values() {
    let world = World::new().await;
    let wallets = "source_key,party_key,product,currency,state,opened_on\n\
        w1,p1,main,KWD,active,2020-01-01\nw9,nobody,main,KWD,active,2020-01-01\n\
        d1,p1,main,KWD,active,2020-01-01\nd1,p1,main,KWD,active,2020-02-30\n\
        d2,p1,main,KWD,active,2020-01-01\nd2,p1,main,KWD,active,2020-01-01\n";
    let balances = "source_key,wallet_key,currency,available,held,as_of\n\
        b1,w1,KWD,-1.000,0,2026-12-01\nb2,w9,KWD,,0,2026-12-01\n";
    let consents = "source_key,party_key,purpose,version,given_at,proof_reference\n\
        c1,p1,offers,1,2020-01-01,\n";
    let loans = "source_key,party_key,product,currency,principal_rest,interest_due,schedule,start\n\
        l1,p1,cash,XAF,100,1,2027-01-01=50;2027-02-01=49,2026-01-01\n";
    let outlets = "source_key,party_key,outlet_code,location,class,secret\n";
    let files = [
        ("person", PEOPLE),
        ("wallet", wallets),
        ("opening_balance", balances),
        ("consent", consents),
        ("loan", loans),
        ("outlet", outlets),
    ];
    let run = world.checked("test", &files, &[]).await;
    assert_eq!(world.shown(&run).await["state"], "prepared");
    let answer = world
        .ok(APPROVER, "GetErrorFile", json!({"runId": run}))
        .await;
    let found = reasons(&answer);
    for wanted in [
        "wallet:3:party_key:reference_invalid",
        "wallet:5:opened_on:wrong_type",
        "wallet:6:source_key:reference_invalid",
        "wallet:7:source_key:reference_invalid",
        "opening_balance:2:available:negative_balance",
        "opening_balance:3:available:missing_field",
        "consent:2:proof_reference:missing_field",
        "loan:2:schedule:schedule_differs",
        "outlet:null:header:unknown_column",
    ] {
        assert!(found.iter().any(|f| f == wanted), "{wanted} in {found:?}");
    }
    assert!(!answer.to_string().contains("nobody"));
    let report = world
        .ok(APPROVER, "GetQualityReport", json!({"runId": run}))
        .await;
    assert_ne!(report["fields"], json!([]));
    // A file that lost its end is not read.
    let run = world
        .checked("test", &[("person", PEOPLE.trim_end())], &[])
        .await;
    let answer = world
        .ok(APPROVER, "GetErrorFile", json!({"runId": run}))
        .await;
    assert_eq!(reasons(&answer), ["person:null:file:unreadable"]);
}

// Verifies: MIG-016, MIG-035.
#[tokio::test]
async fn a_card_number_a_wrong_sum_a_packed_file_and_a_path_are_refused() {
    let world = World::new().await;
    let run = world.start("test", &["card", "person"], &[]).await;
    let cards = "source_key,party_key,processor_reference,product,state\n\
        k1,p1,4111 1111 1111 1111,debit,active\n";
    assert_eq!(
        world.upload(&run, "card", cards).await,
        Err("WLT-2606".into())
    );
    let named = PEOPLE.replace("Stone", "4111-1111-1111-1111");
    assert_eq!(
        world.upload(&run, "person", &named).await,
        Err("WLT-2606".into())
    );
    let left = "SELECT count(*) FROM migration.part WHERE sealed IS NOT NULL";
    assert_eq!(world.db.ask(left), "0");
    let edits: [(&str, Value); 4] = [
        ("/part/head/sha256", json!("0".repeat(64))),
        ("/part/head/mediaType", json!("application/zip")),
        ("/part/head/sizeBytes", json!("2000000")),
        ("/objectType", json!("../person")),
    ];
    for (place, value) in edits {
        let mut request = part(&run, "person", PEOPLE);
        match request.pointer_mut(place) {
            Some(old) => *old = value,
            None => panic!("{place}"),
        }
        let asked = world.ask(PREPARER, "UploadFile", request).await;
        assert!(asked.is_err(), "{place}");
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM migration.file"), "0");
    // Kept sealed.
    world.upload(&run, "person", PEOPLE).await.unwrap();
    let plain = "SELECT count(*) FROM migration.part WHERE position('Stone'::bytea IN sealed) > 0";
    assert_eq!(world.db.ask(plain), "0");
}

const ONE: &str = "pty_01m8qedc00e008000000000001";

// Verifies: MIG-020, MIG-021, MIG-022, MIG-023, MIG-025.
// Example: MIG-021/a.
#[tokio::test]
async fn a_weak_or_double_match_links_nothing_until_staff_decide() {
    let world = World::new().await;
    {
        let mut test = world.test.state.lock().unwrap();
        // The telephone agrees, the date of birth does not; both persons point at one party.
        test.candidates
            .insert("1000001".into(), vec![candidate(ONE, false, true, false)]);
        test.candidates
            .insert("1000002".into(), vec![candidate(ONE, true, false, true)]);
    }
    let run = world.checked("test", &[("person", PEOPLE)], &[]).await;
    let id = json!({"runId": run});
    let list = world.ok(APPROVER, "ListMatches", id.clone()).await;
    let mut matches = list["matches"].as_array().unwrap().clone();
    matches.sort_by_key(|m| m["line"].as_u64());
    assert_eq!(matches.len(), 2);
    assert!(matches.iter().all(|m| m["state"] == "open"));
    assert!(!list.to_string().contains("1000001"));
    world.ok(PREPARER, "StartTrial", id.clone()).await;
    assert!(world.approve(&run).await.is_err(), "open matches");
    let link = |at: usize| json!({"matchId": matches[at]["matchId"], "partyId": ONE});
    world.ok(APPROVER, "LinkParty", link(1)).await;
    assert_eq!(
        world.ask(APPROVER, "LinkParty", link(0)).await,
        Err("WLT-2600".into())
    );
    let decide =
        |at: usize, what: &str| json!({"matchId": matches[at]["matchId"], "decision": what});
    world.ok(APPROVER, "DecideMatch", decide(1, "unlink")).await;
    world.ok(APPROVER, "LinkParty", link(1)).await;
    world.ok(APPROVER, "DecideMatch", decide(0, "create")).await;
    world.approve(&run).await.unwrap();
    assert!(
        world
            .ask(APPROVER, "DecideMatch", decide(1, "unlink"))
            .await
            .is_err()
    );
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    let test = world.test.state.lock().unwrap();
    assert_eq!(test.objects.len(), 1);
    assert!(
        !test.objects[0].1.contains_key("telephone"),
        "a held number is not taken"
    );
}

// Verifies: MIG-032, MIG-033, MIG-034, MIG-037, MIG-038.
// Example: MIG-034/a.
#[tokio::test]
async fn codes_history_payees_and_schedules_are_taken_over_safely() {
    let world = World::new().await;
    let payees = "source_key,party_key,kind,destination,label\n\
        y1,p1,bank,open,Rent\ny2,p1,bank,closed,Old\n";
    let schedules = "source_key,party_key,payee_key,currency,amount,rule,next_date\n\
        s1,p1,y1,KWD,1.500,monthly,2027-01-01\n";
    let merchants = "source_key,party_key,merchant_code\nm1,p2,shop1\n";
    let codes = "source_key,old_code,merchant_key,till\nt1,OLD-1,m1,till_1\n";
    let history = "source_key,wallet_key,time,type_text,currency,amount,direction,\
        counterparty_masked,old_reference\nh1,w1,2025-01-01,payment,KWD,2.000,out,A.,r1\n";
    let points = "source_key,party_key,balance,expiry\nq1,p1,40,2027-06-01\n";
    let files = [
        ("person", PEOPLE),
        ("wallet", WALLETS),
        ("payee", payees),
        ("schedule", schedules),
        ("merchant", merchants),
        ("code_translation", codes),
        ("points", points),
        ("history", history),
    ];
    *world.controls.lock().unwrap() = json!({"pointsTotal": "40"});
    let run = world.approved(&files, &[]).await;
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    {
        let live = world.live.state.lock().unwrap();
        let active: Vec<_> = live
            .objects
            .iter()
            .filter(|o| o.0 == "payee" || o.0 == "schedule")
            .map(|o| o.2)
            .collect();
        assert_eq!(active, [true, false, false]);
        assert!(live.journals.is_empty());
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM migration.history"), "1");
    // Only a system asks for a code; the rows stand for it.
    let kept = format!(
        "SELECT till FROM migration.old_code WHERE value_hash = '\\x{}' \
         AND valid_until > now() + interval '729 days'",
        World::mark("old_code", "OLD-1")
    );
    assert_eq!(world.db.ask(&kept), "till_1");
}

/// What the role of the module can never write, whoever makes it write.
// Verifies: MIG-001, MIG-005, MIG-004, MIG-016, MIG-043.
#[tokio::test]
async fn the_database_refuses_what_the_document_does_not_draw() {
    let world = World::new().await;
    let run = world.approved(&FILES, &totals()).await;
    world.upload(&run, "person", BALANCES).await.unwrap_err();
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'migration.Execute', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    for statement in [
        "UPDATE migration.file SET sha256 = sha256('other')",
        "UPDATE migration.run SET state = 'accepted', accepted_by = 'x' WHERE state = 'approved'",
        "UPDATE migration.run SET approved_by = prepared_by WHERE state = 'approved'",
        "UPDATE migration.run SET state = 'compared' WHERE state = 'approved'",
        "UPDATE migration.line SET sealed = '\\x00'",
        "UPDATE migration.total SET old_total = 1",
        "DELETE FROM migration.run",
        &format!(
            "INSERT INTO migration.signature SELECT id, '{FINANCE}', 'x' FROM migration.run \
             WHERE state = 'approved'"
        ),
        "INSERT INTO migration.opening SELECT 'live', 'w', id, 'KWD', 5, 0, true \
         FROM migration.run WHERE state = 'approved'",
    ] {
        let role = "SET LOCAL ROLE migration_write";
        let done = world
            .db
            .psql("migration", &["BEGIN", cause, role, statement, "COMMIT"]);
        assert!(done.is_err(), "{statement}");
    }
    // Content of a run that has not ended stays.
    let mut context = world.context();
    world.module.purge(&mut context).await.unwrap();
    let kept = "SELECT count(*) > 0 FROM migration.line WHERE sealed IS NOT NULL";
    assert_eq!(world.db.ask(kept), "t");
}
