// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Records, stop orders, roots and the cover as a rule.

use proofs::Instant;
use proofs::Word as _;
use wallet_verify::roots::{Public, verify};
use wallet_verify::{Entry, Fault, start};
use wallet_watch::{By, Mark, Network, Settings, StaffKeys, StaffSigned};

use crate::support::{self, TestKey, World, stamp, uuid, w};
use crate::{PAYEE, available, journal, world};

fn record(part: &str, peer: &str, kind: &str) -> String {
    let (op, chain) = if kind == "start" {
        ("program.start", "i1")
    } else {
        ("call_refused", "i1")
    };
    let build = "aa".repeat(32);
    crate::records::body(part, &crate::records::chain(chain), kind, op, peer, &build)
}

struct Cut(std::sync::Mutex<Vec<String>>);

impl Network for Cut {
    fn cut_off(&self, part: &str) -> Result<(), Fault> {
        self.0.lock().unwrap().push(part.into());
        Ok(())
    }
}

// Verifies: SAF-001, SAF-022, SAF-031.
// Example: SAF-031/a.
#[tokio::test]
async fn records_that_are_missing_twice_or_foreign_are_refused_and_silence_is_noticed() {
    let settings = Settings {
        silent_part: 200,
        stop_ack: 200,
        ..Settings::default()
    };
    let world = World::new(settings).await;
    world
        .owner
        .batch_execute("INSERT INTO watch.release VALUES (repeat('aa', 32))")
        .await
        .unwrap();
    let first = Entry::after((0, start()), record("engine", "guard", "start")).unwrap();
    let second = Entry::after(
        (1, first.hash().unwrap()),
        record("engine", "guard", "signal"),
    )
    .unwrap();
    let third = Entry::after(
        (2, second.hash().unwrap()),
        record("guard", "engine", "signal"),
    )
    .unwrap();
    let put = |e: &Entry| {
        let e = [e.clone()];
        let watch = &world.watch;
        async move {
            watch
                .records("engine", &crate::records::chain("i1"), &e)
                .await
        }
    };
    assert_eq!(put(&second).await, Err(Fault::Missing));
    put(&first).await.unwrap();
    assert_eq!(put(&first).await, Err(Fault::Twice));
    let mut forged = second.clone();
    forged.prev = start();
    assert_eq!(put(&forged).await, Err(Fault::Broken));
    put(&second).await.unwrap();
    assert_eq!(
        put(&third).await,
        Err(Fault::Form),
        "a part tells only for itself"
    );
    let now = u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    let mark = async |seq: u64, hash: proofs::Hash, at: u64, signer: &str| {
        let content = format!(
            "mark engine {} {seq} {} {at} {}",
            crate::records::chain("i1"),
            hash.write(),
            support::CELL
        );
        let signature = support::signature(signer, content.as_bytes());
        let mark = Mark {
            part: "engine",
            instance: &crate::records::chain("i1"),
            seq,
            hash,
            at,
            signature: &signature,
        };
        world.watch.mark(&mark, &support::Signed).await
    };
    let head = second.hash().unwrap();
    assert_eq!(
        mark(
            2,
            head,
            now,
            &format!("guard/{}", crate::records::chain("i1"))
        )
        .await,
        Err(Fault::Signature)
    );
    assert_eq!(
        mark(
            2,
            head,
            now - 60_000,
            &format!("engine/{}", crate::records::chain("i1"))
        )
        .await,
        Err(Fault::Missing)
    );
    assert_eq!(
        mark(
            2,
            head,
            now,
            &format!("engine/{}", crate::records::chain("i1"))
        )
        .await,
        Ok(())
    );
    assert_eq!(
        mark(
            2,
            head,
            now,
            &format!("engine/{}", crate::records::chain("i1"))
        )
        .await,
        Err(Fault::Twice)
    );
    assert_eq!(
        mark(
            3,
            third.hash().unwrap(),
            now + 1,
            &format!("engine/{}", crate::records::chain("i1"))
        )
        .await,
        Err(Fault::Broken)
    );
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    world.watch.compare().await.unwrap();
    let kinds = world.text("SELECT kind FROM watch.finding").await;
    assert!(
        kinds.contains("silent_part") && kinds.contains("chain_broken"),
        "{kinds}"
    );
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    world
        .watch
        .stop("part:engine", "silent_part", By::Staff("stf_a"))
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let cut = Cut(std::sync::Mutex::default());
    assert_eq!(world.watch.enforce(&cut).await.unwrap(), ["engine"]);
    world.watch.confirm(1, "engine").await.unwrap();
    assert_eq!(
        world.watch.enforce(&cut).await.unwrap(),
        Vec::<String>::new()
    );
}

struct Staff;

impl StaffKeys for Staff {
    fn signed(&self, staff: &str, content: &[u8], signature: &[u8]) -> bool {
        signature == [staff.as_bytes(), content].concat()
    }
}

// Verifies: SAF-033, SAF-034, SAF-036.
// Example: SAF-033/a.
#[tokio::test]
async fn orders_are_numbered_signed_for_one_cell_and_lifted_by_nobody_alone() {
    let (world, _) = world(Settings {
        auto_stop_limit: 1,
        ..Settings::default()
    })
    .await;
    let party = |n: u32| format!("party:pty_01jv00000000000000000000{n:02}");
    assert_eq!(
        world
            .watch
            .stop(&party(1), "signal", By::Software)
            .await
            .unwrap(),
        Some(1)
    );
    assert_eq!(
        world
            .watch
            .stop(&party(1), "signal", By::Software)
            .await
            .unwrap(),
        Some(1)
    );
    assert_eq!(
        world
            .watch
            .stop(&party(2), "signal", By::Software)
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        world
            .watch
            .stop(&party(2), "own_stop", By::Person)
            .await
            .unwrap(),
        Some(2)
    );

    let orders = world.watch.orders(0).await.unwrap();
    let keys = TestKey::new("watch", 1).keys::<proofs::Stop>(&stamp("watch"));
    let own = stamp("watch");
    let elsewhere = w("cel_01jv0000000000000000000009");
    let now = Instant::from_millis(
        u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis(),
        )
        .unwrap(),
    )
    .unwrap();
    let read = |text: &str, cell| {
        let expected = proofs::Expected {
            issuer: own.issuer.as_str(),
            audience: own.audience.as_str(),
            cell,
            env: own.env,
            now,
            tolerance: proofs::Tolerance::from_millis(5000).unwrap(),
        };
        proofs::Statement::received(text.to_owned())
            .check::<proofs::Stop>(&expected, &keys, proofs::RegisterEntry::entered)
            .map(|s| (s.body().n, s.body().until.is_some()))
    };
    assert_eq!(
        read(&orders[0].statement, &own.cell).ok(),
        Some((1, true)),
        "a stop by software ends by itself"
    );
    assert_eq!(read(&orders[1].statement, &own.cell).ok(), Some((2, false)));
    assert!(read(&orders[0].statement, &elsewhere).is_err());
    let unsigned = orders[0].statement.rsplit_once('.').unwrap().0;
    assert!(read(&format!("{unsigned}.{}", "A".repeat(86)), &own.cell).is_err());

    let content = format!("lift 1 {} {}", party(1), support::CELL);
    let signature = |who: &str| [who.as_bytes(), content.as_bytes()].concat();
    let (one, two) = (signature("stf_a"), signature("stf_b"));
    let lift = |a: (&'static str, Vec<u8>), b: (&'static str, Vec<u8>)| {
        let watch = &world.watch;
        async move {
            let two = [
                StaffSigned {
                    staff: a.0,
                    signature: &a.1,
                },
                StaffSigned {
                    staff: b.0,
                    signature: &b.1,
                },
            ];
            watch.lift(1, &Staff, two).await
        }
    };
    assert_eq!(
        lift(("stf_a", one.clone()), ("stf_a", one.clone())).await,
        Err(Fault::Signature)
    );
    assert_eq!(
        lift(("stf_a", one.clone()), ("stf_b", vec![0])).await,
        Err(Fault::Signature)
    );
    assert_eq!(
        lift(("stf_a", one.clone()), ("stf_b", two.clone())).await,
        Err(Fault::Store),
        "too early"
    );
    world
        .owner
        .batch_execute("UPDATE watch.setting SET value = 0 WHERE name = 'lift_wait_ms'")
        .await
        .unwrap();
    assert_eq!(lift(("stf_a", one), ("stf_b", two)).await, Ok(3));

    let books = support::connect(
        world.port,
        "wallet_watch",
        &world.database.replace("cell", "books"),
    )
    .await;
    for values in [
        "(9, 'stop', 'cell', 'x', 'software', NULL, NULL, NULL, 's')",
        "(4, 'lift', 'cell', 'x', 'software', 2, 'a', 'b', 's')",
        "(4, 'lift', 'x', 'x', 'staff:a', 2, 'a', 'a', 's')",
    ] {
        let sql = format!(
            "INSERT INTO watch.stop_order (n, action, scope, reason, by, of_n, first_signer, second_signer, statement) VALUES {values}"
        );
        assert!(books.execute(&sql, &[]).await.is_err(), "{values}");
    }
}

// Verifies: SAF-023, SAF-024.
// Example: SAF-024/a.
#[tokio::test]
async fn a_record_removed_from_the_archive_is_named_with_its_minute() {
    let (world, _) = world(Settings::default()).await;
    world.run_tap().await.unwrap();
    let second = TestKey::new("second", 2);
    let witness = stamp("auditor");
    assert_eq!(world.watch.root((&witness, &second)).await.unwrap(), 1);
    world
        .cell_tx("engine", &journal(1, "p2p_transfer", 1, 2, 5))
        .await;
    world.run_tap().await.unwrap();
    assert_eq!(world.watch.root((&witness, &second)).await.unwrap(), 2);
    let first = TestKey::new("watch", 1);
    let mut keys_watch = first.keys::<proofs::Root>(&stamp("watch"));
    let public = Public {
        watch: (stamp("watch"), std::mem::take(&mut keys_watch)),
        second: (witness.clone(), second.keys::<proofs::Witness>(&witness)),
    };
    let archive = wallet_verify::Folder(world.folder.clone());
    assert_eq!(verify(&archive, &public, 2), Ok(()));
    assert_eq!(
        verify(&archive, &public, 3).unwrap_err().fault,
        Fault::Missing
    );
    let stream = world.folder.join(format!("changes.{}", world.database));
    let last = std::fs::read_dir(&stream).unwrap().count();
    let removed = stream.join(last.to_string());
    let bytes = std::fs::read(&removed).unwrap();
    std::fs::remove_file(&removed).unwrap();
    let unfit = verify(&archive, &public, 2).unwrap_err();
    assert_eq!((unfit.root, unfit.fault), (2, Fault::Missing));
    assert!(unfit.after.is_some());
    let mut changed = bytes.clone();
    let at = changed.len() - 5;
    changed[at] ^= 1;
    std::fs::write(&removed, changed).unwrap();
    assert_eq!(verify(&archive, &public, 2).unwrap_err().root, 2);
}

// Verifies: SAF-012.
// Example: SAF-012/a.
#[tokio::test]
async fn the_cover_never_exceeds_what_proven_movements_give() {
    let world = World::new(Settings::default()).await;
    let owner = &world.owner;
    owner
        .batch_execute(&format!(
            "INSERT INTO watch.account VALUES ('{}', '{PAYEE}', 'ETB')",
            uuid(1)
        ))
        .await
        .unwrap();
    let (mut proven, mut state) = (0_i64, 7_u64);
    for n in 1..=600_u32 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let amount = i64::try_from(state >> 54).unwrap() + 1;
        let verdict =
            ["proven", "unproven", "false", "waiting"][usize::try_from((state >> 8) % 4).unwrap()];
        let side = if (state >> 16) % 3 == 0 {
            "debit"
        } else {
            "credit"
        };
        let id = uuid(n + 10);
        let sql = format!(
            "INSERT INTO watch.movement (id, type, party, source, destination, destination_party, currency, amount, total, created_ms, verdict) \
             VALUES ('{id}', 't', 'p', '{id}', '{id}', 'p', 'ETB', {amount}, {amount}, 1, '{verdict}'); \
             INSERT INTO watch.journal VALUES ('{id}', '{id}', NULL); \
             INSERT INTO watch.line VALUES ('{id}', 1, '{}', '{side}', {amount}, 'ETB', {n})",
            uuid(1)
        );
        owner.batch_execute(&sql).await.unwrap();
        proven += match (side, verdict) {
            ("debit", _) => -amount,
            (_, "proven") => amount,
            _ => 0,
        };
        if n % 20 == 0 {
            assert_eq!(available(&world, 1).await, proven.max(0).to_string());
        }
    }
}
