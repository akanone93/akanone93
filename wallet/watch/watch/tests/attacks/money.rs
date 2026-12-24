// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money: verdicts, changed rows, the tap, the catalogue and inbound money.

use proofs::{Amount, Connector, Hash, InboundSeen, Instant, Seen};
use wallet_verify::Fault;
use wallet_watch::Settings;

use crate::support::{self, TestKey, World, stamp, uuid, w};
use crate::{Phone, available, confirmation, hex, journal, proof, verdict, world};

// Verifies: SAF-003.
// Example: SAF-003/a.
#[tokio::test]
async fn the_identity_of_the_tap_reads_no_table_and_writes_nothing() {
    let (world, _) = world(Settings::default()).await;
    assert!(
        world
            .tap
            .query("SELECT * FROM ledger.account", &[])
            .await
            .is_err()
    );
    let insert = format!(
        "INSERT INTO ledger.journal VALUES ('{}', NULL, NULL, NULL)",
        uuid(1)
    );
    assert!(world.tap.execute(&insert, &[]).await.is_err());
    let books = support::connect(
        world.port,
        "wallet_watch",
        &world.database.replace("cell", "books"),
    )
    .await;
    for sql in [
        "DELETE FROM watch.line",
        "UPDATE watch.line SET amount = 1",
        "UPDATE watch.account SET owner = 'x'",
        "DELETE FROM watch.finding",
        "DELETE FROM watch.stop_order",
        "INSERT INTO watch.release VALUES ('mine')",
        "UPDATE watch.setting SET value = 999999",
    ] {
        assert!(books.execute(sql, &[]).await.is_err(), "{sql}");
    }
}

// Verifies: SAF-010, SAF-012, SAF-014, SAF-019.
// Example: SAF-014/a.
#[tokio::test]
async fn only_a_confirmed_payment_raises_the_cover_and_an_invented_one_is_stopped() {
    let (world, phone) = world(Settings::default()).await;
    let (content, _) = confirmation(50_000, 1);
    let mut paid = journal(1, "p2p_transfer", 1, 2, 50_000);
    paid.push(proof(1, &phone.sealed(&content)));
    world.cell_tx("engine", &paid).await;
    world.run_tap().await.unwrap();
    assert_eq!(verdict(&world, 1).await, "proven");
    assert_eq!(available(&world, 2).await, "50000");
    assert!(world.watch.cover().await.is_ok());

    // A balanced journal that nobody confirmed.
    world
        .cell_tx("engine", &journal(2, "p2p_transfer", 1, 2, 100_000_000))
        .await;
    world.run_tap().await.unwrap();
    assert_eq!(verdict(&world, 2).await, "waiting");
    assert_eq!(available(&world, 2).await, "50000");
    tokio::time::sleep(std::time::Duration::from_millis(3100)).await;
    world.watch.overdue_proofs().await.unwrap();
    assert_eq!(verdict(&world, 2).await, "unproven");
    assert_eq!(available(&world, 2).await, "50000");
    assert_eq!(
        world
            .text("SELECT count(*) FROM watch.stop_order WHERE scope LIKE 'account:%'")
            .await,
        "2"
    );
    // The content of the proof is nowhere in clear.
    let held = world
        .text("SELECT encode(sealed, 'escape') FROM watch.proof")
        .await;
    assert!(!held.contains("p2p") && !held.contains("Abebe"));
}

// Verifies: SAF-010.
#[tokio::test]
async fn a_confirmation_counts_once_and_only_for_its_amount_and_key() {
    let (world, phone) = world(Settings::default()).await;
    let (content, _) = confirmation(700, 2);
    let mut first = journal(1, "p2p_transfer", 1, 2, 700);
    first.push(proof(1, &phone.sealed(&content)));
    let mut again = journal(2, "p2p_transfer", 1, 2, 700);
    again.push(proof(2, &phone.sealed(&content)));
    let (other, _) = confirmation(700, 3);
    let mut more = journal(3, "p2p_transfer", 1, 2, 701);
    more.push(proof(3, &phone.sealed(&other)));
    let (fourth, _) = confirmation(700, 4);
    let mut stranger = journal(4, "p2p_transfer", 1, 2, 700);
    stranger.push(proof(4, &Phone::new().sealed(&fourth)));
    let mut unknown = journal(5, "float_topup", 1, 2, 700);
    unknown.push(proof(5, &phone.sealed(&fourth)));
    for tx in [first, again, more, stranger, unknown] {
        world.cell_tx("engine", &tx).await;
    }
    world.run_tap().await.unwrap();
    let mut all = Vec::new();
    for n in 1..=5 {
        all.push(verdict(&world, n).await);
    }
    assert_eq!(all, ["proven", "false", "false", "false", "unproven"]);
    // Three false movements within ten minutes tighten the cell.
    let level = "SELECT level FROM watch.stop_order WHERE scope = 'cell'";
    assert_eq!(world.text(level).await, "tightened");
}

// Verifies: SAF-020.
// Example: SAF-020/a.
#[tokio::test]
async fn a_line_that_is_changed_removed_or_made_without_cause_is_found_and_stopped() {
    let (world, _) = world(Settings::default()).await;
    world
        .cell_tx("engine", &journal(1, "p2p_transfer", 1, 2, 900))
        .await;
    let line = format!("journal_id = '{}' AND line_no = 2", uuid(2001));
    world
        .cell_tx(
            "engine",
            &[format!(
                "UPDATE ledger.line SET amount = 9000, cause_id = {{c}} WHERE {line}"
            )],
        )
        .await;
    world
        .cell_tx("engine", &[format!("DELETE FROM ledger.line WHERE {line}")])
        .await;
    world
        .cell
        .batch_execute(&format!(
            "UPDATE ledger.account SET currency = 'ETB' WHERE id = '{}'",
            uuid(1)
        ))
        .await
        .unwrap();
    world.run_tap().await.unwrap();
    let kinds = world.text("SELECT DISTINCT kind FROM watch.finding").await;
    assert!(
        kinds.contains("line_changed") && kinds.contains("uncaused_change"),
        "{kinds}"
    );
    let scopes = world
        .text("SELECT DISTINCT scope FROM watch.stop_order")
        .await;
    assert!(
        scopes.contains("module:ledger") && scopes.contains("account:lac_"),
        "{scopes}"
    );
}

// Verifies: SAF-002, RCV-014, SAF-013.
#[tokio::test]
async fn a_stopped_or_slow_tap_gives_no_cover_and_loses_nothing() {
    let (world, phone) = world(Settings {
        stream_delay: 500,
        ..Settings::default()
    })
    .await;
    assert_eq!(world.watch.cover().await, Err(Fault::Missing));
    world.run_tap().await.unwrap();
    assert!(world.watch.cover().await.is_ok());
    let (content, _) = confirmation(300, 5);
    let mut paid = journal(1, "p2p_transfer", 1, 2, 300);
    paid.push(proof(1, &phone.sealed(&content)));
    world.cell_tx("engine", &paid).await;
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    // The tap is away: the watch says nothing about money.
    assert_eq!(world.watch.cover().await, Err(Fault::Missing));
    assert_eq!(world.run_tap().await.unwrap(), 1);
    assert_eq!(verdict(&world, 1).await, "proven");
    assert_eq!(world.run_tap().await.unwrap(), 0);
    // A permit that is missing stops the cover.
    let permit = format!(
        "INSERT INTO watch.permit (n, movement, statement, amount, currency, destination) \
         VALUES (2, '{}', 'x', 1, 'ETB', 'x')",
        uuid(1001)
    );
    world.owner.batch_execute(&permit).await.unwrap();
    assert_eq!(world.watch.cover().await, Err(Fault::Missing));
}

// Verifies: SAF-021.
// Example: SAF-021/a.
#[tokio::test]
async fn a_new_role_or_right_is_found() {
    let (world, _) = world(Settings::default()).await;
    let slot = world.database.replace("cell", "slot");
    let tap = wallet_tap::Tap {
        client: &world.tap,
        database: &world.database,
        slot: &slot,
        publication: "watch",
    };
    world
        .cell
        .batch_execute("GRANT SELECT ON ledger.line TO wallet_tap")
        .await
        .unwrap();
    tap.catalogue(&world.watch).await.unwrap();
    assert_eq!(
        world.text("SELECT kind FROM watch.finding").await,
        "foreign_schema"
    );
}

// Verifies: SAF-015, SAF-017.
// Example: SAF-015/a.
#[tokio::test]
async fn inbound_money_counts_within_the_limits_and_only_with_its_original_message() {
    let (world, _) = world(Settings::default()).await;
    let connector = TestKey::new("connector", 3);
    let statement = |n: u32, amount: u64| {
        let body = Connector {
            connector: w("bank-one"),
            external_ref: w(&format!("ref-{n}")),
            raw_hash: Hash::of(b"raw"),
            seen: Seen::Inbound(InboundSeen {
                amount: Amount::new(amount).unwrap(),
                currency: w("ETB"),
                to: w(&confirmation(1, 1).1),
                from_hash: Hash::of(b"from"),
                network_time: Instant::from_millis(1000).unwrap(),
            }),
        };
        let at = |ms| Instant::from_millis(ms).unwrap();
        stamp("connector")
            .sign(
                &connector,
                &format!("seen-{n}"),
                (at(1000), at(60_000)),
                &body,
            )
            .unwrap()
    };
    // The same statement read by the watch itself, or signed with a connector's key.
    let delivered = |n: u32, amount: u64, signer: (&str, u8)| {
        let body = Connector {
            connector: w("bank-one"),
            external_ref: w(&format!("ref-{n}")),
            raw_hash: Hash::of(b"statement"),
            seen: Seen::Inbound(InboundSeen {
                amount: Amount::new(amount).unwrap(),
                currency: w("ETB"),
                to: w(&confirmation(1, 1).1),
                from_hash: Hash::of(b"sender"),
                network_time: Instant::from_millis(1000).unwrap(),
            }),
        };
        let at = |ms| Instant::from_millis(ms).unwrap();
        stamp(signer.0)
            .sign(
                &TestKey::new(signer.0, signer.1),
                &format!("delivered-{n}"),
                (at(1000), at(60_000)),
                &body,
            )
            .unwrap()
    };
    let original = |n: u32, amount: u64| {
        let hash = hex(Hash::of(confirmation(1, 1).1.as_bytes()).as_bytes());
        format!(
            "INSERT INTO watch.original VALUES ('bank-one', 'ref-{n}', {amount}, 'ETB', '\\x{hash}')"
        )
    };
    let now = Instant::from_millis(2000).unwrap();
    for (n, amount) in [(1, 900), (2, 900), (3, 5000), (4, 100)] {
        world
            .cell_tx("engine", &journal(n, "bank_transfer_in", 3, 2, amount))
            .await;
    }
    world.run_tap().await.unwrap();
    for (n, amount) in [(1, 900), (2, 900), (3, 5000)] {
        world
            .owner
            .batch_execute(&original(n, amount))
            .await
            .unwrap();
        world
            .watch
            .inbound(&uuid(1000 + n), statement(n, amount), now)
            .await
            .unwrap();
    }
    // 900 counts; the second would pass what may be open, the third what one may be.
    assert_eq!(available(&world, 2).await, "900");
    let deliver = |statement| world.watch.second_delivery(statement, now);
    assert_eq!(
        deliver(delivered(3, 5000, ("connector", 3))).await,
        Err(Fault::Signature),
        "a connector cannot confirm itself"
    );
    assert_eq!(deliver(delivered(3, 5000, ("delivery", 8))).await, Ok(true));
    assert_eq!(deliver(delivered(2, 901, ("delivery", 8))).await, Ok(false));
    assert!(
        world
            .text("SELECT kind FROM watch.finding")
            .await
            .contains("message_differs")
    );
    assert_eq!(available(&world, 2).await, "5900");
    // What no bank has confirmed by the end of the next business day stops counting.
    world
        .watch
        .overdue_inbound(4_000_000_000_000)
        .await
        .unwrap();
    assert_eq!(available(&world, 2).await, "5000");
    // The connector reports money that no original message holds.
    world
        .watch
        .inbound(&uuid(1004), statement(4, 100), now)
        .await
        .unwrap();
    assert_eq!(verdict(&world, 4).await, "false");
    assert_eq!(
        world
            .text("SELECT scope FROM watch.stop_order WHERE scope LIKE 'connector:%'")
            .await,
        "connector:bank-one"
    );
}

// Verifies: SAF-002, SAF-012.
#[tokio::test]
async fn a_fault_stops_its_own_stream_and_the_cover_but_not_the_others() {
    let settings = Settings {
        cover_batch: 1,
        ..Settings::default()
    };
    let (world, _) = world(settings).await;
    let other = World::new(Settings::default()).await;
    // A second database of the same cell.
    world
        .owner
        .execute("INSERT INTO watch.source VALUES ($1)", &[&other.database])
        .await
        .unwrap();
    let slot = world.database.replace("cell", "slot");
    let second = other.database.replace("cell", "slot");
    let tap = |client, database, slot| wallet_tap::Tap {
        client,
        database,
        slot,
        publication: "watch",
    };
    let taps = [
        tap(&world.tap, world.database.as_str(), slot.as_str()),
        tap(&other.tap, other.database.as_str(), second.as_str()),
    ];
    let good = wallet_tap::run_all(&taps, &world.watch, 10_000).await;
    assert!(good.iter().all(|(_, r)| r.is_ok()));
    // Two accounts of persons: two batches, numbered one after the other.
    let batches = world.watch.cover().await.unwrap();
    assert_eq!(batches.len(), 2);
    assert_eq!(
        world
            .text("SELECT n FROM watch.counter WHERE name = 'cover'")
            .await,
        "2"
    );

    // A movement without an amount cannot be read into the books.
    let broken = format!(
        "INSERT INTO movement.movement (id, movement_type, cause_id) VALUES ('{}', 'x', {{c}})",
        uuid(1)
    );
    world.cell_tx("engine", &[broken]).await;
    other
        .cell_tx("engine", &journal(1, "p2p_transfer", 1, 2, 5))
        .await;
    let results = wallet_tap::run_all(&taps, &world.watch, 10_000).await;
    assert_eq!(results[0].1, Err(Fault::Form));
    assert_eq!(results[1].1, Ok(1), "the other stream goes on");
    assert_eq!(world.watch.cover().await, Err(Fault::Missing));
    let found = format!("changes.{}", world.database);
    assert!(
        world
            .text("SELECT subject FROM watch.finding WHERE kind = 'chain_broken'")
            .await
            .contains(&found)
    );
}
