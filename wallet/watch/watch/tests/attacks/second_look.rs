// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A taken portal or part against the second look, and a taken part against the decoys.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use proofs::{Effect, Hash, Instant, Object, StaffContent, StaffKind, Value};
use wallet_verify::{Entry, Fault};
use wallet_watch::{Planter, Settings, Verdict};

use crate::records::{body, chain};
use crate::support::{Signed, World, signature, uuid, w};

const MAKER: &str = "stf_01jv0000000000000000000009";

fn complete(amount: &str, note: &str) -> String {
    let mut object = Object::new();
    for (name, value) in [
        ("amount", amount),
        ("currency", "ETB"),
        ("new_limit", note),
        ("old_limit", "1"),
        ("to", "phone:+251911000000"),
    ] {
        object.put(name, Value::Text(value.into())).unwrap();
    }
    object.write()
}

fn content(complete: &str, amount: u64) -> String {
    StaffContent {
        kind: StaffKind::Batch,
        op: w("settlement.Release"),
        reference: w("bat_1"),
        digest: Hash::of(complete.as_bytes()),
        effect: Effect::Neutral,
        amount: Some(proofs::Amount::new(amount).unwrap()),
        currency: Some(w("ETB")),
        to: Some(w("phone:+251911000000")),
        not_before: Instant::from_millis(1).unwrap(),
        expires: Instant::from_millis(4_000_000_000_000).unwrap(),
    }
    .write()
    .unwrap()
}

async fn prepare(world: &World, n: u32, content: &str, complete: &str) {
    let row = format!(
        "INSERT INTO staff.change VALUES ('{}', 'S3', '{content}', '{complete}', '{MAKER}', {{c}})",
        uuid(n)
    );
    world.cell_tx("engine", &[row]).await;
    world.run_tap().await.unwrap();
}

// Verifies: SAF-044, SAF-046.
#[tokio::test]
async fn the_console_shows_and_signs_only_what_the_complete_content_says() {
    let world = World::new(Settings::default()).await;
    let watch = &world.watch;
    let true_one = complete("500000000", "2");
    let signed = content(&true_one, 500_000_000);
    prepare(&world, 1, &signed, &true_one).await;
    let shown = watch.shown_change(&uuid(1)).await.unwrap();
    assert_eq!(shown.digest, Hash::of(true_one.as_bytes()));
    assert_eq!(shown.money_went_before, Some(false));
    assert_eq!(shown.asked_this_month, 1);
    let field = |name: &str| shown.fields.iter().find(|f| f.name == name).unwrap();
    assert_eq!(field("amount").new, Some(vec!["500000000".to_owned()]));
    assert_eq!(field("limit").old, Some(vec!["1".to_owned()]));
    assert_eq!(field("limit").new, Some(vec!["2".to_owned()]));

    // Signed content that says 5,000 for a change of 5,000,000, another content than the one
    // named, and a value that would be drawn in another order.
    let lies = [
        (content(&true_one, 500_000), true_one.clone()),
        (signed.clone(), complete("500000", "2")),
        (
            content(&complete("5", "1\u{202e}0"), 5),
            complete("5", "1\u{202e}0"),
        ),
    ];
    for (n, (content, complete)) in (2..).zip(lies) {
        prepare(&world, n, &content, &complete).await;
        assert!(watch.shown_change(&uuid(n)).await.is_err(), "{n}");
        let sign = signature("stf_b", content.as_bytes());
        let given = watch.give(&uuid(n), "stf_b", false, &sign, &Signed).await;
        assert!(given.is_err(), "{n}");
    }
    let kinds = world.text("SELECT DISTINCT kind FROM watch.finding").await;
    assert_eq!(kinds, "change_differs");

    let of = |who: &str, text: &str| signature(who, text.as_bytes());
    let id = uuid(1);
    let give = async |who: &str, objection: bool, sign: Vec<u8>| {
        watch.give(&id, who, objection, &sign, &Signed).await
    };
    assert_eq!(
        give(MAKER, false, of(MAKER, &signed)).await,
        Err(Fault::Signature)
    );
    // An approval is no objection and an objection no approval.
    assert_eq!(
        give("stf_b", true, of("stf_b", &signed)).await,
        Err(Fault::Signature)
    );
    assert_eq!(give("stf_b", false, of("stf_b", &signed)).await, Ok(1));
    assert_eq!(give("stf_b", false, of("stf_b", &signed)).await, Ok(1));
    let against = format!("object {signed}");
    assert_eq!(give("stf_c", true, of("stf_c", &against)).await, Ok(2));
    assert_eq!(
        give("stf_d", false, of("stf_d", &signed)).await,
        Err(Fault::Twice)
    );
    let all = watch.signatures(0).await.unwrap();
    assert_eq!(all.iter().map(|g| g.n).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(watch.signatures(1).await.unwrap().len(), 1);
    assert!(!watch.open_changes().await.unwrap().contains(&id));

    // A part that writes the change again is found.
    let other = complete("1", "2");
    let again =
        format!("UPDATE staff.change SET complete = '{other}', cause_id = {{c}} WHERE id = '{id}'");
    world.cell_tx("engine", &[again]).await;
    world.run_tap().await.unwrap();
    let kinds = world.text("SELECT DISTINCT kind FROM watch.finding").await;
    assert!(kinds.contains("change_altered"), "{kinds}");
}

#[derive(Default)]
struct Line(AtomicU32, Mutex<Vec<String>>);

impl Planter for Line {
    fn plant(&self, _: &str) -> Result<String, Fault> {
        let n = self.0.fetch_add(1, Ordering::SeqCst);
        Ok(format!("pty_{n:026}"))
    }

    fn remove(&self, _: &str, reference: &str) -> Result<(), Fault> {
        self.1.lock().unwrap().push(reference.to_owned());
        Ok(())
    }
}

/// A read of these IDs by a part, for a person of staff.
async fn read_of(world: &World, part: &str, subject: &str) -> Result<(), Fault> {
    let chain = chain("i1");
    let build = "aa".repeat(32);
    let head = world.watch.record_head(part, &chain).await?;
    let start = body(part, &chain, "start", "program.start", "none", &build);
    let start = Entry::after(head, start)?;
    let mut read = Object::read(
        body(part, &chain, "read", "a.Read", "none", &build).as_bytes(),
        65_536,
    )
    .unwrap();
    read.put("principal", Value::Text(MAKER.into())).unwrap();
    read.put("subjects", Value::List(vec![subject.into()]))
        .unwrap();
    let read = Entry::after((start.seq, start.hash()?), read.write())?;
    world.watch.records(part, &chain, &[start, read]).await
}

// Verifies: SAF-040, SAF-041, SAF-042, SAF-045.
// Example: SAF-041/a.
#[tokio::test]
async fn decoys_stop_who_touches_them_and_no_answer_tells_them() {
    let world = World::new(Settings::default()).await;
    world
        .owner
        .batch_execute("INSERT INTO watch.release VALUES (repeat('aa', 32))")
        .await
        .unwrap();
    let (watch, line) = (&world.watch, Line::default());
    watch.renew_decoys(&line).await.unwrap();
    let count =
        "SELECT kind || ' ' || count(*) FROM watch.decoy WHERE removed_at IS NULL GROUP BY kind";
    assert_eq!(
        world.text(count).await,
        "address 3,customer 20,file 3,key 3,staff 3,table 3"
    );
    watch.renew_decoys(&line).await.unwrap();
    assert_eq!(line.0.load(Ordering::SeqCst), 35, "nothing while young");
    world
        .owner
        .batch_execute("UPDATE watch.decoy SET planted_at = planted_at - interval '30 days'")
        .await
        .unwrap();
    watch.renew_decoys(&line).await.unwrap();
    assert_eq!(line.1.lock().unwrap().len(), 35);
    assert_eq!(
        world
            .text("SELECT count(*) FROM watch.decoy WHERE removed_at IS NULL")
            .await,
        "35"
    );

    // The intake answers a decoy as it answers anybody, and reacts apart from it.
    let decoy = format!("pty_{:026}", 36);
    assert_eq!(read_of(&world, "people", &decoy).await, Ok(()));
    assert_eq!(
        read_of(&world, "api", "pty_01jv0000000000000000000001").await,
        Ok(())
    );
    assert_eq!(world.text("SELECT count(*) FROM watch.finding").await, "0");
    watch.compare().await.unwrap();
    let findings = "SELECT subject FROM watch.finding WHERE kind = 'decoy_touched'";
    assert_eq!(
        world.text(findings).await,
        format!("part:people,staff:{MAKER}")
    );
    let stops = "SELECT scope || ' ' || reason FROM watch.stop_order";
    assert_eq!(world.text(stops).await, "part:people finding");

    let unknown = uuid(7);
    let answers = watch.verdicts(&[&unknown, &unknown]).await.unwrap();
    assert_eq!(answers, [Verdict::NotYetProven; 2]);
    let many = vec![unknown.as_str(); 101];
    assert_eq!(watch.verdicts(&many).await, Err(Fault::Form));
}
