// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The real program `wallet-watch` beside the program under test: its database, its key, its
//! start and a stop order of a person with the right to it.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use kit_request::Part;
use kit_testdb::TestDb;

use crate::harness::{
    Authority, CELL, Installation, NOW, Running, database_address, free_port, home,
};

/// The database of the watch, in a schema of its own.
fn schema(db: &TestDb) {
    // Roles belong to the whole server, and another test may have a watch of its own there.
    for role in ["wallet_watch LOGIN", "wallet_tap LOGIN REPLICATION"] {
        let role = format!(
            "DO $$ BEGIN CREATE ROLE {role}; \
             EXCEPTION WHEN duplicate_object OR unique_violation THEN NULL; END $$"
        );
        db.psql("postgres", &[&role]).unwrap();
    }
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../watch/watch/migrations"
    );
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    for file in files {
        db.psql("postgres", &[&std::fs::read_to_string(file).unwrap()])
            .unwrap();
    }
}

/// Builds and starts the watch, and tells the program under test where it is and by which key
/// it signs.
pub fn start(db: &TestDb, installation: &Installation) -> Running {
    let folder = installation.folder.join("watch");
    let (running, listen, key) = serve(db, &folder, &installation.authority);
    std::fs::write(installation.folder.join("keys/watch"), key).unwrap();
    let conf = installation.folder.join("people.conf");
    let own = std::fs::read_to_string(&conf).unwrap();
    std::fs::write(&conf, format!("{own}watch.address = {listen}\n")).unwrap();
    running
}

/// The watch in `folder`, with its address and the line of its key as a program reads it.
pub fn serve(db: &TestDb, folder: &Path, authority: &Authority) -> (Running, SocketAddr, String) {
    schema(db);
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("watch-build");
    let built = Command::new(env!("CARGO"))
        .args([
            "build",
            "--quiet",
            "--offline",
            "-p",
            "wallet-watch",
            "--target-dir",
        ])
        .arg(&target)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../watch"))
        .status()
        .unwrap();
    assert!(built.success());
    let random = SystemRandom::new();
    let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random).unwrap();
    let pair =
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, document.as_ref()).unwrap();
    let public: String = pair
        .public_key()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    std::fs::create_dir_all(folder.join("keys")).unwrap();
    std::fs::write(folder.join("keys/signing"), document.as_ref()).unwrap();
    std::fs::write(folder.join("keys/signing.kid"), "watch-1").unwrap();
    let part = Part::Shared("watch");
    let own = authority.issue(&[&home(part).identity(part)], NOW);
    authority.folder(&folder.join("certificates"), &own);
    let listen: SocketAddr = free_port();
    let at = folder.to_str().unwrap();
    let settings = format!(
        "cell.id = {CELL}\ncell.environment = test\nserver.listen = {listen}\n\
         database.address = {}\ndatabase.name = {}\ncertificates.folder = {at}/certificates\n\
         keys.folder = {at}/keys\narchive.folder = {at}/archive\n",
        database_address(),
        db.ask("SELECT current_database()")
    );
    std::fs::write(folder.join("program.conf"), settings).unwrap();
    let log = std::fs::File::create(folder.join("log")).unwrap();
    let child = Command::new(target.join("debug/wallet-watch"))
        .arg(folder.join("program.conf"))
        .env_clear()
        .stdout(Stdio::null())
        .stderr(Stdio::from(log))
        .spawn()
        .unwrap();
    (Running(child), listen, format!("watch-1 {public}\n"))
}

/// Stop order number `n`; the watch signs it when it serves it.
pub fn stop(db: &TestDb, n: u32, scope: &str, reason: &str) {
    db.psql(
        "wallet_watch",
        &[&format!(
            "INSERT INTO watch.stop_order (n, action, scope, reason, by, restriction, statement) \
             VALUES ({n}, 'stop', '{scope}', '{reason}', 'staff:stf_1', 'stop', 'served-signed')"
        )],
    )
    .unwrap();
}
