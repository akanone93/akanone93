// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the watch holds and what its identity may call (SAF-061, SAF-063).

use std::fs;
use std::path::Path;

use serde_json::Value;
use wallet_watch::Settings;

use crate::support::{World, uuid};
use crate::{PAYEE, PAYER, PHONE, Phone, confirmation, hex, journal, proof, verdict};

fn files(folder: &Path, into: &mut Vec<String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, into);
        } else {
            into.push(String::from_utf8_lossy(&fs::read(path).unwrap()).into_owned());
        }
    }
}

/// Every row of every table, with all its columns, and every object of the archive.
async fn held(world: &World) -> Vec<String> {
    let tables = "SELECT string_agg(format('%I.%I', schemaname, tablename), ' ') FROM pg_tables \
                  WHERE schemaname NOT IN ('pg_catalog', 'information_schema')";
    let tables: String = world.owner.query_one(tables, &[]).await.unwrap().get(0);
    let mut all = Vec::new();
    for table in tables.split(' ') {
        let rows = format!("SELECT t::text FROM {table} t");
        for row in world.owner.query(&rows, &[]).await.unwrap() {
            all.push(format!("{table} {}", row.get::<_, String>(0)));
        }
    }
    files(&world.folder, &mut all);
    all
}

// Verifies: SAF-063.
#[tokio::test]
async fn a_payment_leaves_no_personal_value_in_clear_in_the_watch() {
    let world = World::new(Settings::default()).await;
    let phone = Phone::new();
    let key = "INSERT INTO watch.person_key VALUES ($1, $2, 'approval')";
    world
        .owner
        .execute(key, &[&PAYER, &phone.public()])
        .await
        .unwrap();
    // What the phone confirmed holds number and name; the rows of the cell hold IDs and the
    // number of a wallet, as the database of the cell keeps them.
    let (content, _) = confirmation(50_000, 1);
    let number = PHONE.trim_start_matches("phone:");
    assert!(
        content.contains(number) && content.contains("Abebe"),
        "the test has what to find"
    );
    let mut cell = vec![
        format!(
            "INSERT INTO ledger.account VALUES ('{}', '{PAYER}', 'ETB', {{c}})",
            uuid(1)
        ),
        format!(
            "INSERT INTO ledger.account VALUES ('{}', '{PAYEE}', 'ETB', {{c}})",
            uuid(2)
        ),
        format!(
            "INSERT INTO wallet.wallet VALUES ('{}', '4719305826', '{}', {{c}})",
            uuid(50),
            uuid(2)
        ),
    ];
    cell.extend(journal(2, "p2p_transfer", 1, 2, 50_000));
    cell.push(proof(2, &phone.sealed(&content)));
    world.cell_tx("engine", &cell).await;
    world.run_tap().await.unwrap();
    assert_ne!(verdict(&world, 2).await, "");
    let all = held(&world).await;
    assert!(all.len() > 10);
    let clear = [number, &number[1..], "Abebe", "Bikila"];
    for needle in clear
        .iter()
        .flat_map(|n| [(*n).to_owned(), hex(n.as_bytes())])
    {
        let found = all.iter().find(|one| one.contains(&needle));
        assert!(found.is_none(), "{needle} in {found:?}");
    }
}

/// The text of a file of the workspace.
fn read(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(path)).unwrap()
}

// Verifies: SAF-061.
#[test]
fn the_identity_of_the_watch_is_in_no_list_of_callers_but_for_its_own_orders() {
    let guard = read("guard/guard/src/service/operations.rs");
    let named: Vec<&str> = guard
        .lines()
        .filter(|l| l.contains("home.watch.identity"))
        .collect();
    assert_eq!(named.len(), 1, "{named:?}");
    assert!(
        named[0]
            .trim_start()
            .starts_with("Self::PutCover | Self::PutStop | Self::ReadRecords =>"),
        "{named:?}"
    );
    // The gate takes from the watch its stops only.
    let gate = read("guard/gate/src/gate.rs");
    let named: Vec<&str> = gate
        .lines()
        .filter(|l| l.contains("caller == watch."))
        .collect();
    assert_eq!(named.len(), 1, "{named:?}");
    assert!(named[0].contains("let stop ="), "{named:?}");
    // The operations that the registers open to the module `watch`: its own orders, and what
    // the watch note names as open. Nothing else may come in.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut open = Vec::new();
    for entry in fs::read_dir(root.join("registers/purposes")).unwrap() {
        let text = fs::read_to_string(entry.unwrap().path()).unwrap();
        operations(&serde_json::from_str(&text).unwrap(), &mut open);
    }
    open.sort();
    assert_eq!(
        open,
        [
            "config.GetSnapshot",
            "config.WatchSnapshots",
            "guard.GetPolicy",
            "guard.GetState",
            "guard.ListRefusals",
            "guard.PutCover",
            "guard.PutStop",
            "staff.GetLists",
            "staff.PrepareChange",
            "staff.WatchLists",
        ]
    );
}

/// Every operation whose list of modules names `watch`.
fn operations(value: &Value, into: &mut Vec<String>) {
    let named = value["modules"]
        .as_array()
        .is_some_and(|m| m.iter().any(|m| m == "watch"));
    if let (true, Some(operation)) = (named, value["operation"].as_str()) {
        into.push(operation.to_owned());
    }
    match value {
        Value::Array(all) => all.iter().for_each(|one| operations(one, into)),
        Value::Object(all) => all.values().for_each(|one| operations(one, into)),
        _ => {}
    }
}
