// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The damage report on a planted intruder, and how long it takes.

use std::time::Instant;

use wallet_watch::{About, Certainty, Section, Settings};

use crate::support::{World, uuid};

const DAY: u64 = 86_400_000;
const PART: &str = "support";

fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    u64::try_from(since.unwrap().as_millis()).unwrap()
}

/// `count` records of a part over the last 30 days, `first` numbering their stream.
async fn fill(world: &World, part: &str, kind: &str, count: u32, subjects: &str) {
    let sql = format!(
        "INSERT INTO watch.record (stream, seq, part, kind, op, peer, build, at_ms, instance, module,
         subjects, purpose, trace, received_at)
         SELECT 'records.{part}.{kind}', n, '{part}', '{kind}', 'a.Read', 'people', 'b', 0, 'i', 'm',
         {subjects}, CASE WHEN '{kind}' = 'read' THEN 'support.View' END, 't',
         clock_timestamp() - (n % 43200) * interval '1 minute' FROM generate_series(1, {count}) n"
    );
    world.owner.batch_execute(&sql).await.unwrap();
}

// Verifies: SAF-050, SAF-051, SAF-052, RCV-003.
// Example: RCV-003/a.
#[tokio::test]
async fn the_report_names_what_the_intruder_did_and_what_it_cannot_see() {
    let world = World::new(Settings::default()).await;
    let watch = &world.watch;
    world
        .owner
        .batch_execute(&format!(
            "INSERT INTO watch.may_call VALUES ('{PART}', 'a.Read', 'people');
             INSERT INTO watch.may_change VALUES ('ledger', 'ledger.line');
             INSERT INTO watch.account SELECT gen_random_uuid(),
                 'pty_' || lpad(n::text, 26, '0'), 'ETB' FROM generate_series(1, 50) n;
             INSERT INTO watch.decoy (kind, reference) VALUES ('customer', 'pty_{:026}')",
            50
        ))
        .await
        .unwrap();
    fill(
        &world,
        PART,
        "read",
        40,
        "ARRAY['pty_' || lpad(n::text, 26, '0')]",
    )
    .await;
    fill(&world, PART, "denied", 2, "'{}'").await;
    // One row changed directly, without a cause.
    let account = format!(
        "INSERT INTO ledger.account VALUES ('{}', 'x', 'ETB', NULL)",
        uuid(5)
    );
    world.cell.batch_execute(&account).await.unwrap();
    world.run_tap().await.unwrap();

    let ask = |from, until| watch.report(About::Part(PART), from, until);
    let report = ask(now() - 40 * DAY, now() + 60_000).await.unwrap();
    let has = |section, certainty, start: &str| {
        report
            .lines
            .iter()
            .any(|l| l.section == section && l.certainty == certainty && l.what.starts_with(start))
    };
    let read = &report.persons[&("support.View".to_owned(), Certainty::Proven)];
    assert_eq!(read.len(), 40);
    let possible = &report.persons[&("any".to_owned(), Certainty::Possible)];
    assert_eq!(possible.len(), 9, "the decoy is not a person to inform");
    assert!(has(
        Section::Calls,
        Certainty::Proven,
        "denied a.Read people 2"
    ));
    assert!(has(
        Section::Changes,
        Certainty::Possible,
        "without_cause ledger.account insert 1"
    ));
    assert!(has(
        Section::Reach,
        Certainty::Possible,
        "call a.Read people"
    ));
    assert!(has(
        Section::Reach,
        Certainty::Excluded,
        "change ledger.line"
    ));
    // Records of 30 days: the ten days before are named, not left out.
    assert!(has(Section::Missing, Certainty::Possible, "no_records"));
    assert_eq!(
        report.trusted_until, None,
        "nothing is witnessed without a root"
    );

    world
        .owner
        .batch_execute("INSERT INTO watch.root VALUES (1, '\\x00')")
        .await
        .unwrap();
    let report = ask(now() - 30 * DAY, now()).await.unwrap();
    let found: i64 = world
        .owner
        .query_one(
            "SELECT floor(extract(epoch FROM min(found_at)) * 1000)::bigint FROM watch.finding",
            &[],
        )
        .await
        .unwrap()
        .get(0);
    let trusted = report.trusted_until.unwrap();
    assert!(trusted < u64::try_from(found).unwrap());
    assert_eq!(trusted % 60_000, 0);
    let empty = watch
        .report(About::Key("never-used"), now() - DAY, now())
        .await
        .unwrap();
    assert!(empty.lines.iter().any(|l| l.what.starts_with("no_records")));
}

// Verifies: SAF-050.
#[tokio::test]
async fn the_time_of_the_report_grows_no_faster_than_the_records() {
    let world = World::new(Settings::default()).await;
    let mut times = Vec::new();
    for (part, count) in [("api", 50_000_u32), ("engine", 200_000)] {
        let person = "ARRAY['pty_' || lpad((n % 5000)::text, 26, '0')]";
        fill(&world, part, "read", count, person).await;
        world
            .owner
            .batch_execute("ANALYZE watch.record")
            .await
            .unwrap();
        let start = Instant::now();
        let report = world
            .watch
            .report(About::Part(part), now() - 31 * DAY, now() + 60_000)
            .await
            .unwrap();
        times.push(start.elapsed());
        assert_eq!(report.persons.values().map(Vec::len).sum::<usize>(), 5000);
    }
    eprintln!("report over 50,000 and 200,000 records: {times:?}");
    assert!(times[1].as_secs() < 60, "{times:?}");
}
