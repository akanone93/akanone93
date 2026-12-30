// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! From an empty database server to a payment, over the real programs.

#![allow(
    clippy::unwrap_used,
    clippy::disallowed_types,
    reason = "a failed step stops the test, which starts the programs"
)]

use std::path::Path;
use std::process::Command;

use cell_sim::release::CELL;
use cell_sim::{Database, Programs, create, pay};
use kit_ids::{Clock as _, SystemClock};
use kit_testdb::TestDb;

const NAME: &str = "cell_payment";

fn built(package: &str) {
    let done = Command::new(env!("CARGO"))
        .args(["build", "--offline", "--quiet", "-p", package])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status();
    assert!(done.unwrap().success(), "{package}");
}

// Verifies: CFG-090 (E).
#[tokio::test(flavor = "multi_thread")]
async fn a_new_cell_serves_and_carries_out_a_payment() {
    for package in [
        "walletctl",
        "staff-part",
        "people-part",
        "risk-part",
        "engine-part",
    ] {
        built(package);
    }
    let _server = TestDb::new(&[]).await;
    let server = format!("wallet-testdb-{}", std::process::id());
    let out = Command::new("docker")
        .args(["port", &server, "5432/tcp"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let database = Database {
        address: text.lines().next().unwrap(),
        name: NAME,
    };
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cell");
    drop(std::fs::remove_dir_all(&folder));
    std::fs::create_dir_all(&folder).unwrap();
    let binaries = Path::new(env!("CARGO_BIN_EXE_cell-sim")).parent().unwrap();
    let begun = SystemClock.now().unix_millis();
    let told = create(&folder, binaries, database).await.unwrap();
    assert!(told.starts_with("cell created: "), "{told}");
    let programs = Programs::start(&folder, binaries, database).unwrap();
    assert!(programs.states().iter().all(|(_, ready)| *ready));
    // Recovery §1: a whole cell from the release line in an hour.
    let took = SystemClock.now().unix_millis() - begun;
    assert!(took < 3_600_000, "{took} ms");
    let paid = pay(&folder, &programs).await.unwrap();
    // The amount, the fee of 500 and its tax of 12 %; the receiver gets the whole amount.
    assert_eq!((paid.payer, paid.receiver), (89_440, 10_000));
    // Every program takes a new certificate while it runs.
    programs.renew().unwrap();
    let second = pay(&folder, &programs).await.unwrap();
    assert_eq!((second.payer, second.receiver), (89_440, 10_000));
    assert_ne!(second.movement, paid.movement);
    // The books of the running cell are proven from outside it.
    std::fs::create_dir_all(folder.join("keys")).unwrap();
    let prover = format!("prover-1 {}\n", "21".repeat(32));
    std::fs::write(folder.join("keys/prove"), prover).unwrap();
    let copy = folder.join("copy.conf");
    let named = format!(
        "cell.id = {CELL}\ndatabase.address = {}\ndatabase.name = {NAME}\nkeys.folder = {}\n",
        database.address,
        folder.join("keys").display()
    );
    std::fs::write(&copy, named).unwrap();
    let proof = Command::new(binaries.join("walletctl"))
        .args(["ledger", "prove"])
        .arg(&copy)
        .env_clear()
        .output()
        .unwrap();
    let said = String::from_utf8([proof.stdout, proof.stderr].concat()).unwrap();
    assert!(proof.status.success(), "{said}");
    // Nobody can create the cell a second time over the running one.
    let again = create(&folder, binaries, database).await;
    assert!(again.unwrap_err().to_string().starts_with("WLT-1567"));
}
