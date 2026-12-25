// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every automatic reaction with a planted intruder and the real order, and the orders as a part
//! obeys them.

use std::sync::Mutex;

use proofs::{
    Instant, Keys, LiftProof, PhoneSignature, Scope, SentEvidence, SentMethod, ServiceLevel, Stop,
    StopAction, UnprovenLift, Word as _,
};
use wallet_receiver::{OrderError, Receiver, Source};
use wallet_verify::{Entry, Fault};
use wallet_watch::{By, Hands, Served, Settings, StaffSigned};

use crate::support::{self, Signed, TestKey, World, signature, stamp, w};

#[derive(Default)]
struct Done(Mutex<Vec<String>>);

impl Hands for Done {
    fn carry_out(&self, kind: &str, subject: &str) -> Result<(), Fault> {
        self.0.lock().unwrap().push(format!("{kind} {subject}"));
        Ok(())
    }
}

fn now() -> Instant {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    Instant::from_millis(u64::try_from(since.unwrap().as_millis()).unwrap()).unwrap()
}

async fn tell(world: &World, part: &str, instance: &str, kind: &str, op: &str, peer: &str) {
    let chain = crate::records::chain(instance);
    let (seq, hash) = world.watch.record_head(part, &chain).await.unwrap();
    if seq == 0 && kind != "start" {
        Box::pin(tell(
            world,
            part,
            instance,
            "start",
            "program.start",
            "none",
        ))
        .await;
    }
    let (seq, hash) = if seq == 0 && kind != "start" {
        world.watch.record_head(part, &chain).await.unwrap()
    } else {
        (seq, hash)
    };
    let build = if part == "jobs" { "bb" } else { "aa" }.repeat(32);
    let body = crate::records::body(part, &chain, kind, op, peer, &build);
    let entry = Entry::after((seq, hash), body).unwrap();
    world.watch.records(part, &chain, &[entry]).await.unwrap();
}

// Verifies: SAF-022, SAF-032.
#[tokio::test]
async fn each_finding_of_an_intruder_brings_its_reaction_without_a_person() {
    let world = World::new(Settings::default()).await;
    world
        .owner
        .batch_execute(
            "INSERT INTO watch.release VALUES (repeat('aa', 32));
             INSERT INTO watch.profile VALUES ('people', 'read', 1);
             INSERT INTO watch.connector_exit VALUES ('cbe', 'bank')",
        )
        .await
        .unwrap();
    tell(&world, "api", "i1", "decoy", "a.B", "x").await;
    tell(&world, "keys", "i1", "key", "key-7", "guard").await;
    tell(&world, "api", "i2", "signal", "foreign_release", "rel-9").await;
    for instance in ["i1", "i2", "i3"] {
        tell(
            &world,
            "engine",
            instance,
            "signal",
            "forbidden_ability",
            "x",
        )
        .await;
    }
    for _ in 0..2 {
        tell(&world, "people", "i1", "read", "a.Read", "x").await;
    }
    tell(&world, "jobs", "i1", "start", "program.start", "none").await;
    // The other side of a key has had the time of a mark.
    tokio::time::sleep(std::time::Duration::from_millis(5_100)).await;
    world.watch.compare().await.unwrap();
    world
        .watch
        .day(&[("00000000-0000-4000-8000-000000000001", 5)])
        .await
        .unwrap();
    let done = Done::default();
    world.watch.act(&done).await.unwrap();
    let done = done.0.lock().unwrap().join("\n");
    for expected in [
        "replace_keep_memory engine/000000000000000000000000000000f1",
        "halve_rate people",
        "cut_off part:jobs",
        "call_staff decoy_touched part:api",
        "call_staff day_difference",
    ] {
        assert!(done.contains(expected), "{expected}: {done}");
    }
    let stops = world.text("SELECT scope FROM watch.stop_order").await;
    for scope in [
        "part:api",
        "key:key-7",
        "release:rel-9",
        "part:engine",
        "cell",
    ] {
        assert!(stops.split(',').any(|s| s == scope), "{scope}: {stops}");
    }
    assert!(!stops.contains("part:people"), "the first halves only");
    assert_eq!(
        world
            .text("SELECT level FROM watch.stop_order WHERE scope = 'cell'")
            .await,
        "tightened"
    );
    assert_eq!(world.watch.act(&Done::default()).await, Ok(0));
}

fn receiver(part: &str) -> Receiver<Signed> {
    let watch = stamp("watch");
    let keys: Keys = TestKey::new("watch", 1).keys::<proofs::Stop>(&watch);
    let source = Source {
        issuer: watch.issuer,
        audience: stamp(part).audience,
        cell: watch.cell,
        env: watch.env,
        keys,
    };
    Receiver::new(source, Signed, 60_000)
}

fn two(content: &str) -> [(String, Vec<u8>); 2] {
    ["stf_a", "stf_b"].map(|who| (who.to_owned(), signature(who, content.as_bytes())))
}

// Verifies: PRF-010, SAF-033, SAF-035.
// Example: PRF-010/a.
#[tokio::test]
async fn a_part_obeys_orders_of_its_own_cell_in_any_order_of_arrival_and_lifts_nothing_alone() {
    let world = World::new(Settings::default()).await;
    let owner = "UPDATE watch.setting SET value = 0 WHERE name = 'lift_wait_ms'";
    world.owner.batch_execute(owner).await.unwrap();
    let watch = &world.watch;
    let staff = By::Staff("stf_a");
    watch.stop("exit:bank", "signal", staff).await.unwrap();
    watch.stop("connector:cbe", "signal", staff).await.unwrap();
    watch
        .level(ServiceLevel::Safe, "signal", staff)
        .await
        .unwrap();
    let scope = |text| Scope::read(text).unwrap();
    let cell = stamp("watch").cell;
    let signed = |content: String| two(&content);
    let lift_of_1 = signed(wallet_receiver::lift_content(
        1,
        &scope("exit:bank"),
        None,
        &cell,
    ));
    let [a, b] = &lift_of_1;
    let pair = |x: &(String, Vec<u8>), y: &(String, Vec<u8>)| {
        let (x, y) = (x.clone(), y.clone());
        async move {
            let two = [
                StaffSigned {
                    staff: &x.0,
                    signature: &x.1,
                },
                StaffSigned {
                    staff: &y.0,
                    signature: &y.1,
                },
            ];
            watch.lift(1, &Signed, two).await
        }
    };
    assert_eq!(pair(a, b).await, Ok(4));
    let orders = watch.orders(0).await.unwrap();
    let mut part = receiver("guard");
    let at = now();
    assert_eq!(part.level(at), ServiceLevel::Safe, "not heard yet");
    part.heard(0, at);
    assert_eq!(part.level(at), ServiceLevel::Normal);

    // No signature, another cell, or a changed text is nothing.
    let unsigned = Served {
        statement: orders[0].statement.rsplit_once('.').unwrap().0.to_owned() + ".AAAA",
        lift: None,
    };
    assert_eq!(part.receive(&unsigned, at), Err(OrderError::Refused));
    let watch_stamp = stamp("watch");
    let mut other = Source {
        issuer: watch_stamp.issuer.clone(),
        audience: stamp("guard").audience,
        cell: w("cel_01jv0000000000000000000009"),
        env: watch_stamp.env,
        keys: TestKey::new("watch", 1).keys::<proofs::Stop>(&watch_stamp),
    };
    other.env = watch_stamp.env;
    let mut elsewhere = Receiver::new(other, Signed, 60_000);
    assert_eq!(elsewhere.receive(&orders[0], at), Err(OrderError::Refused));

    // Order 2 before order 1: its scope is stopped and the whole cell is held.
    part.heard(4, at);
    assert_eq!(part.receive(&orders[1], at), Ok(2));
    assert!(part.holds_the_cell() && part.stopped(&scope("exit:network"), at));
    assert_eq!(part.level(at), ServiceLevel::Closed);
    // The lift before what it lifts: the earlier order never comes back.
    let stripped = Served {
        statement: orders[3].statement.clone(),
        lift: None,
    };
    assert_eq!(part.receive(&stripped, at), Err(OrderError::NotLifted));
    let mut alone = orders[3].clone();
    let signers = &mut alone.lift.as_mut().unwrap().signers;
    signers[1] = signers[0].clone();
    assert_eq!(part.receive(&alone, at), Err(OrderError::NotLifted));
    assert_eq!(part.receive(&orders[3], at), Ok(4));
    assert_eq!(part.receive(&orders[2], at), Ok(3));
    assert_eq!(part.receive(&orders[0], at), Ok(1));
    assert!(!part.holds_the_cell());
    assert!(!part.stopped(&scope("exit:bank"), at), "lifted by two");
    assert!(part.stopped(&scope("connector:cbe"), at));
    assert_eq!(part.level(at), ServiceLevel::Safe);
    assert_eq!(part.receive(&orders[1], at), Ok(2), "again changes nothing");

    // A wider level needs two signatures over that level.
    let content = wallet_receiver::lift_content(3, &Scope::Cell, Some(ServiceLevel::Normal), &cell);
    let wider = signed(content);
    let two = [
        StaffSigned {
            staff: &wider[0].0,
            signature: &wider[0].1,
        },
        StaffSigned {
            staff: &wider[1].0,
            signature: &wider[1].1,
        },
    ];
    assert_eq!(
        watch.widen(3, ServiceLevel::Normal, &Signed, two).await,
        Ok(5)
    );
    let fifth = watch.orders(4).await.unwrap();
    assert_eq!(part.receive(&fifth[0], at), Ok(5));
    assert_eq!(part.level(at), ServiceLevel::Normal);
    // An order for the cell that staff replaced does not keep software from ordering it again.
    let again = watch
        .level(ServiceLevel::Safe, "signal", By::Software)
        .await;
    assert_eq!(again, Ok(Some(6)));
    let sixth = watch.orders(5).await.unwrap();
    assert_eq!(part.receive(&sixth[0], at), Ok(6));
    assert_eq!(part.level(at), ServiceLevel::Safe);
    // Another order under a used number: somebody lies, and the cell is held.
    let body = proofs::Stop {
        n: 1,
        action: proofs::StopAction::Restrict(proofs::Restrict {
            restriction: proofs::Restriction::Stop,
            scope: scope("exit:card"),
            level: None,
        }),
        reason: w("signal"),
        until: None,
    };
    let times = (at, Instant::from_millis(at.as_millis() + 1_000).unwrap());
    let second = Served {
        statement: stamp("watch")
            .sign(
                &TestKey::new("watch", 1),
                "stp_00000000000000000000000001",
                times,
                &body,
            )
            .unwrap(),
        lift: None,
    };
    assert_eq!(part.receive(&second, at), Err(OrderError::Conflict));
    assert!(part.holds_the_cell());
    assert_eq!(part.level(at), ServiceLevel::Closed);
    // Without word of the watch for longer than the limit the part goes to its safe level.
    let mut quiet = receiver("guard");
    quiet.heard(0, at);
    let later = Instant::from_millis(at.as_millis() + 60_001).unwrap();
    assert_eq!(quiet.level(at), ServiceLevel::Normal);
    assert_eq!(quiet.level(later), ServiceLevel::Safe);
}

/// A lift that claims the evidence of the person, signed with the true key of the watch.
fn by_evidence(n: u64, scope: &str, method: [SentMethod; 2]) -> Served {
    let evidence = method.map(|method| SentEvidence {
        method,
        content: w("content"),
        shown: w("shown"),
        challenge: proofs::Hash::of(b"c"),
        signature: PhoneSignature::from([1; 64]),
        key: proofs::Hash::of(b"added after the stop"),
        device: w("device"),
        pin_proof: (method == SentMethod::Pin).then(|| w("proof")),
    });
    let body = Stop {
        n,
        action: StopAction::Lift(UnprovenLift {
            scope: w(scope),
            level: None,
            needs: LiftProof::Person(evidence.to_vec()),
        }),
        reason: w("own_stop"),
        until: None,
    };
    let id = format!("stp_{n:026}");
    let until = Instant::from_millis(now().as_millis() + 60_000).unwrap();
    let times = (now(), until);
    let statement = stamp("watch")
        .sign(&TestKey::new("watch", 1), &id, times, &body)
        .unwrap();
    Served {
        statement,
        lift: None,
    }
}

fn pair<'a>(x: &'a (&str, Vec<u8>), y: &'a (&str, Vec<u8>)) -> [StaffSigned<'a>; 2] {
    [x, y].map(|(staff, signature)| StaffSigned { staff, signature })
}

// Verifies: SAF-033, SAF-037.
#[tokio::test]
async fn an_own_stop_is_lifted_by_two_staff_and_by_no_unchecked_evidence() {
    let world = World::new(Settings::default()).await;
    let scope = "party:pty_01jv0000000000000000000001";
    let watch = &world.watch;
    let n = watch
        .stop(scope, "own_stop", By::Person)
        .await
        .unwrap()
        .unwrap();
    let mut part = receiver("guard");
    for served in watch.orders(0).await.unwrap() {
        part.receive(&served, now()).unwrap();
    }
    // The content that a person signs for a lift is not declared: no evidence counts.
    let forged = by_evidence(n + 1, scope, [SentMethod::Signature, SentMethod::Pin]);
    let at = now();
    assert_eq!(part.receive(&forged, at), Err(OrderError::NotLifted));
    assert!(part.stopped(&w(scope), at));

    let content = format!("lift {n} {scope} {}", support::CELL);
    let signed = |who: &'static str| (who, signature(who, content.as_bytes()));
    let (a, b) = (signed("stf_a"), signed("stf_b"));
    assert_eq!(
        watch.lift(n, &Signed, pair(&a, &a)).await,
        Err(Fault::Signature)
    );
    // Before `watch.liftWait` the database refuses.
    assert_eq!(
        watch.lift(n, &Signed, pair(&a, &b)).await,
        Err(Fault::Store)
    );
    world
        .owner
        .batch_execute("UPDATE watch.setting SET value = 0 WHERE name = 'lift_wait_ms'")
        .await
        .unwrap();
    watch.lift(n, &Signed, pair(&a, &b)).await.unwrap();
    for served in watch.orders(n).await.unwrap() {
        part.receive(&served, at).unwrap();
    }
    assert!(!part.stopped(&w(scope), at));
}
