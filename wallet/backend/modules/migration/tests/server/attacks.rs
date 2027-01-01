// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks on what takes files over: changed files, repeated lines, raised rights, two
//! old records of one party, decimals, trials, personal values, updates and the purge.

use std::sync::atomic::Ordering;

use migration::Progress;
use serde_json::{Value, json};

use crate::flow::{FILES, PEOPLE, WALLETS, totals};
use crate::owners::candidate;
use crate::world::{APPROVER, FINANCE, PREPARER, World, money};

const PARTY: &str = "pty_01m8qedc00e008000000000001";
const HEAD: &str = "source_key,given_name,family_name,telephone,identity_type,identity_number,\
    birth_date,address,level,evidence\n";

async fn errors(world: &World, run: &str) -> Vec<String> {
    let answer = world
        .ok(APPROVER, "GetErrorFile", json!({"runId": run}))
        .await;
    let lines = answer["lines"].as_array().unwrap();
    let text = |l: &Value, name: &str| l[name].as_str().unwrap_or_default().to_owned();
    lines
        .iter()
        .map(|l| {
            let (of, field) = (text(l, "objectType"), text(l, "field"));
            let code = match text(l, "reason").as_str() {
                "reference_invalid" => "WLT-2603",
                "source_changed" => "WLT-2604",
                _ => "",
            };
            assert_eq!(text(l, "errorCode"), code, "{l}");
            format!("{of}:{}:{field}:{}", l["line"], text(l, "reason"))
        })
        .collect()
}

fn has(found: &[String], wanted: &[&str]) {
    for one in wanted {
        assert!(found.iter().any(|f| f == one), "{one} in {found:?}");
    }
}

// Verifies: MIG-002, MIG-004, MIG-016, MIG-035.
// Example: MIG-002/a.
#[tokio::test]
async fn a_file_changed_after_its_check_or_approval_is_never_executed() {
    let world = World::new().await;
    let run = world.checked("test", &FILES, &totals()).await;
    let other = PEOPLE.replace("Ada", "Eve");
    world.upload(&run, "person", &other).await.unwrap();
    assert_eq!(world.shown(&run).await["state"], "prepared");
    let id = json!({"runId": run});
    assert!(world.ask(PREPARER, "StartTrial", id).await.is_err());
    // A refused card file leaves a run that can still be checked, and says so.
    let cards = world.start("test", &["card"], &[]).await;
    let full = "source_key,party_key,processor_reference,product,state\n\
        k1,p1,4111111111111111,debit,active\n";
    assert_eq!(
        world.upload(&cards, "card", full).await,
        Err("WLT-2606".into())
    );
    world
        .ok(PREPARER, "CheckRun", json!({"runId": cards}))
        .await;
    assert_eq!(world.shown(&cards).await["state"], "prepared");
    has(&errors(&world, &cards).await, &["card:null:file:card_data"]);
    let approved = world.approved(&FILES, &totals()).await;
    let refused = world.upload(&approved, "person", &other).await;
    assert_eq!(refused, Err("WLT-2600".into()));
}

// Verifies: MIG-012, MIG-040.
#[tokio::test]
async fn a_line_twice_a_key_of_two_kinds_and_another_currency_are_refused() {
    let world = World::new().await;
    // The second p1 is broken: the first one is still not taken.
    let people = format!(
        "{PEOPLE}p1,Ada,Stone,+1000009,card,A9,1990-02-30,x,0,\n\
         p3,Cy,Hill,+1000003,card,A3,1990-01-02,x,0,\n"
    );
    let organisations = "source_key,name,telephone,identity_type,identity_number,birth_date,\
        address,level\np3,Acme,+1000007,reg,R1,2000-01-01,y,0\n";
    let wallets = "source_key,party_key,product,currency,state,opened_on\n\
        w1,p3,main,KWD,active,2020-01-01\nw2,p2,main,XAF,active,2020-01-01\n";
    let balances = "source_key,wallet_key,currency,available,held,as_of\n\
        b2,w2,KWD,1.000,0,2026-12-01\n";
    let files = [
        ("organisation", organisations),
        ("person", people.as_str()),
        ("wallet", wallets),
        ("opening_balance", balances),
    ];
    let run = world.checked("test", &files, &[]).await;
    has(
        &errors(&world, &run).await,
        &[
            "person:2:source_key:reference_invalid",
            "person:4:source_key:reference_invalid",
            "wallet:2:party_key:reference_invalid",
            "opening_balance:2:currency:currency_differs",
        ],
    );
}

// Verifies: MIG-040, MIG-042, MIG-045.
#[tokio::test]
async fn amounts_have_the_decimals_of_their_currency() {
    let world = World::new().await;
    let balances = "source_key,wallet_key,currency,available,held,as_of\n\
        b1,w1,KWD,1.2345,0,2026-12-01\nb2,w2,XAF,5000.5,0,2026-12-01\n\
        b3,w3,KWD,1.5,0.001,2026-12-01\n";
    let files = [FILES[0], FILES[1], ("opening_balance", balances)];
    let run = world.approved(&files, &[money("KWD", 1501)]).await;
    has(
        &errors(&world, &run).await,
        &[
            "opening_balance:2:available:wrong_type",
            "opening_balance:3:available:wrong_type",
        ],
    );
    world.live.state.lock().unwrap().safeguarded = vec![money("KWD", 1501)];
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    let live = world.live.state.lock().unwrap();
    let journal = live.journals.values().next().unwrap();
    assert_eq!(
        (journal.1.minor_units(), journal.2.minor_units()),
        (1501, 1)
    );
}

// Verifies: MIG-024, MIG-030.
#[tokio::test]
async fn what_the_owner_does_not_allow_is_reported_and_not_raised() {
    let world = World::new().await;
    world.live.state.lock().unwrap().refuses = vec!["limit", "level"];
    let limits = "source_key,party_key,limit_code,value,until\n\
        l1,p1,daily,4000000000,2027-01-01\n";
    let run = world.approved(&[FILES[0], ("limit", limits)], &[]).await;
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    has(
        &errors(&world, &run).await,
        &["person:2:level:above_allowed", "limit:2:line:above_allowed"],
    );
    // The parties stand and are known, so that they can be undone and are not made twice.
    let known = "SELECT count(*) FROM migration.imported";
    assert_eq!(world.db.ask(known), "2");
    assert_eq!(world.live.state.lock().unwrap().levels, []);
}

// Verifies: MIG-022, MIG-023.
#[tokio::test]
async fn one_party_gets_one_old_record_also_across_runs() {
    let world = World::new().await;
    let first = format!("{HEAD}a,Ada,Stone,+1000001,card,A1,1990-01-02,x,0,\n");
    let second = format!("{HEAD}b,Ada,Stone,+1000008,card,A1,1990-01-02,x,0,\n");
    let run = world.approved(&[("person", &first)], &[]).await;
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    let made = world.db.ask("SELECT target FROM migration.imported");
    for fake in [&world.test, &world.copy, &world.live] {
        let again = candidate(&made, true, false, true);
        let mut state = fake.state.lock().unwrap();
        state.candidates.insert("1000008".into(), vec![again]);
    }
    // The same identity in the same environment: nothing is linked by itself.
    let run = world.checked("test", &[("person", &first)], &[]).await;
    world
        .ok(PREPARER, "StartTrial", json!({"runId": run}))
        .await;
    world.approve(&run).await.unwrap();
    let live = world.checked("live", &[("person", &second)], &[]).await;
    let list = world
        .ok(APPROVER, "ListMatches", json!({"runId": live}))
        .await;
    assert_eq!(list["matches"][0]["state"], "open", "{list}");
    let link = json!({"matchId": list["matches"][0]["matchId"], "partyId": made});
    assert_eq!(
        world.ask(APPROVER, "LinkParty", link).await,
        Err("WLT-2600".into())
    );
}

// Verifies: MIG-006.
#[tokio::test]
async fn a_trial_reaches_no_live_party_wallet_or_event() {
    let world = World::new().await;
    let run = world.approved_in("test", &FILES, &totals()).await;
    world.test.state.lock().unwrap().safeguarded = totals().to_vec();
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    for fake in [&world.copy, &world.live] {
        assert_eq!(fake.state.lock().unwrap().writes, 0);
    }
    assert_eq!(world.db.ask(&events("true")), "0");
}

/// The number of events of the module that fit this condition on their row.
fn events(condition: &str) -> String {
    format!("SELECT count(*) FROM migration.kit_outbox AS o WHERE ({condition})")
}

// Verifies: MIG-011, MIG-016.
#[tokio::test]
async fn no_personal_value_stands_in_an_error_file_an_event_or_a_table() {
    let world = World::new().await;
    world.live.state.lock().unwrap().refuses = vec!["wallet"];
    let people = format!("{PEOPLE}p9,Zed,Quill,+1000001,card,Q7,1990-13-02,x,9,\n");
    let files = [("person", people.as_str()), FILES[1]];
    let run = world.approved(&files, &[]).await;
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    let found = errors(&world, &run).await.join(";");
    let dump = "SELECT string_agg(t, ' ') FROM (SELECT r::text AS t FROM migration.rejection r \
        UNION ALL SELECT l::text FROM migration.line l UNION ALL SELECT m::text FROM migration.run m \
        UNION ALL SELECT q::text FROM migration.request q) AS a";
    let dump = world.db.ask(dump);
    for value in ["Stone", "Quill", "1000001", "High Road", "1990-13-02"] {
        assert!(!found.contains(value), "{value}");
        assert!(!dump.contains(value), "{value}");
        let like = format!("o::text LIKE '%{value}%'");
        assert_eq!(world.db.ask(&events(&like)), "0", "{value}");
    }
}

// Verifies: MIG-014, MIG-024, MIG-025.
// Example: MIG-012/a.
#[tokio::test]
async fn an_earlier_line_changes_only_in_an_update_run_and_raises_nothing_by_itself() {
    let world = World::new().await;
    let history = "source_key,wallet_key,time,type_text,currency,amount,direction,\
        counterparty_masked,old_reference\nh1,w1,2025-01-01,payment,KWD,2.000,out,A.,r1\n";
    let first = [FILES[0], FILES[1], ("history", history)];
    let run = world.approved(&first, &[]).await;
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    finished(&world, &run);
    let writes = world.live.state.lock().unwrap().writes;
    // Another run has the other telephone of party p2 and a higher level without evidence.
    let people = PEOPLE
        .replace("+1000001", "+1000002")
        .replace("+1000002,card,A2", "+1000005,card,A2")
        .replace(",2,doc1", ",3,");
    let other = history.replace("2.000", "9.000");
    let changed = [("person", people.as_str()), FILES[1], ("history", &other)];
    let plain = world.approved(&changed, &[]).await;
    assert_eq!(world.execute(&plain).await, Ok(Progress::Compared));
    assert_eq!(world.live.state.lock().unwrap().writes, writes);
    has(
        &errors(&world, &plain).await,
        &[
            "person:2:line:source_changed",
            "history:2:line:source_changed",
        ],
    );
    finished(&world, &plain);
    world.update.store(true, Ordering::SeqCst);
    let holder = candidate(PARTY, false, true, false);
    world.live.holds("1000002", holder);
    let update = world.approved(&changed, &[]).await;
    assert_eq!(world.execute(&update).await, Ok(Progress::Compared));
    {
        let live = world.live.state.lock().unwrap();
        assert_ne!(live.updates, []);
        for fields in &live.updates {
            assert!(!fields.contains_key("level") && !fields.contains_key("evidence"));
            assert_ne!(
                fields.get("telephone").map(String::as_str),
                Some("+1000002")
            );
        }
        assert_eq!(live.levels.len(), 1);
    }
    has(
        &errors(&world, &update).await,
        &["history:2:line:source_changed"],
    );
}

/// Ends a compared run past its signatures, which other tests cover.
fn finished(world: &World, run: &str) {
    let run = World::row(run);
    let _ = world.db.ask(&format!(
        "BEGIN; SELECT kit.open_cause('by-hand', sha256('a'), 'migration.Execute', \
         '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL); \
         ALTER TABLE migration.run DISABLE TRIGGER USER; \
         UPDATE migration.run SET state = 'finished', accepted_by = '{FINANCE}', \
         ended_at = now() WHERE id = '{run}'; \
         ALTER TABLE migration.run ENABLE TRIGGER USER; COMMIT"
    ));
}

// Verifies: MIG-016.
#[tokio::test]
async fn the_content_of_the_files_goes_after_the_run_ended_and_the_retention() {
    let world = World::new().await;
    let files = [("person", PEOPLE), ("wallet", WALLETS)];
    let run = world.approved(&files, &[]).await;
    assert_eq!(world.execute(&run).await, Ok(Progress::Compared));
    let left = "SELECT (SELECT count(*) FROM migration.part WHERE sealed IS NOT NULL), \
        (SELECT count(*) FROM migration.line l WHERE l.sealed IS NOT NULL AND l.run_id IN \
        (SELECT id FROM migration.run WHERE state = 'finished'))";
    finished(&world, &run);
    let mut context = world.context();
    world.module.purge(&mut context).await.unwrap();
    assert_ne!(world.db.ask(left), "0|0", "inside the retention all stays");
    world.settings.retention.store(0, Ordering::SeqCst);
    world.module.purge(&mut context).await.unwrap();
    let gone = "SELECT count(*) FROM migration.file f WHERE f.deleted_at IS NULL AND f.run_id IN \
        (SELECT id FROM migration.run WHERE state = 'finished')";
    assert_eq!(world.db.ask(gone), "0");
    assert!(world.db.ask(left).ends_with("|0"));
}
