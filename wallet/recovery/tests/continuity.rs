// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The continuity file, written from the books of the watch and read by the program in
//! `reader/`, which shares no code with this crate.

#![allow(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::format_push_string,
    clippy::format_collect,
    clippy::too_many_lines,
    reason = "tests start programs and may stop"
)]

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;

use support::{BOOKS, CELL, TestKey, database, folder, uuid};
use wallet_recovery::continuity::{wallets, write};

const MADE: u64 = 10_000_000_000;
const OWNER_A: &str = "pty_01jv000000000000000000000a";
const OWNER_B: &str = "pty_01jv000000000000000000000b";

/// Accounts 1 and 2 are wallets, 3 is the institution's. Movement 1 is proven and old,
/// 2 proven and new, 3 is false and counts for nothing.
fn books() -> String {
    let (a, b, c) = (uuid(1), uuid(2), uuid(3));
    let mut sql = format!(
        "INSERT INTO watch.account VALUES ('{a}', '{OWNER_A}', 'ETB'), ('{b}', '{OWNER_B}', 'ETB'), \
         ('{c}', NULL, 'ETB');"
    );
    let all = [
        (1, &c, &a, 1_000, 1_000, "proven"),
        (2, &a, &b, 300, MADE - 5, "proven"),
        (3, &a, &b, 700, MADE - 4, "false"),
    ];
    for (n, from, to, amount, at, verdict) in all {
        let (movement, journal) = (uuid(1000 + n), uuid(2000 + n));
        sql += &format!(
            "INSERT INTO watch.movement (id, type, party, source, destination, destination_party, \
             currency, amount, total, created_ms, verdict) VALUES ('{movement}', 'p2p_transfer', \
             '{OWNER_A}', '{from}', '{to}', '', 'ETB', {amount}, {amount}, {at}, '{verdict}');\
             INSERT INTO watch.journal VALUES ('{journal}', '{movement}', NULL);\
             INSERT INTO watch.line VALUES ('{journal}', 1, '{from}', 'debit', {amount}, 'ETB', NULL), \
             ('{journal}', 2, '{to}', 'credit', {amount}, 'ETB', NULL);"
        );
    }
    sql
}

struct Reader {
    program: PathBuf,
    folder: PathBuf,
    public: String,
}

impl Reader {
    fn new(key: &TestKey) -> Self {
        let folder = folder("reader");
        let program = folder.join("reader");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("reader");
        let built = Command::new("go")
            .args(["build", "-o"])
            .arg(&program)
            .arg("main.go")
            .current_dir(source)
            .env("GOWORK", "off")
            .status()
            .unwrap();
        assert!(built.success());
        std::fs::write(folder.join("key"), [7_u8; 32]).unwrap();
        let public = key.public().iter().map(|b| format!("{b:02x}")).collect();
        Self {
            program,
            folder,
            public,
        }
    }

    /// Runs the reader over these bytes with a register of this name.
    fn read(&self, file: &[u8], register: &str, more: &[&str]) -> Result<String, String> {
        let path = self.folder.join("file");
        std::fs::write(&path, file).unwrap();
        let register = self.folder.join(register);
        std::fs::create_dir_all(&register).unwrap();
        let mut command = Command::new(&self.program);
        command
            .arg("-file")
            .arg(path)
            .arg("-register")
            .arg(register);
        command.arg("-key").arg(self.folder.join("key"));
        command.args([
            "-public",
            &self.public,
            "-kid",
            "continuity-2",
            "-cell",
            CELL,
        ]);
        let output = command.args(more).output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        if output.status.success() {
            Ok(text(output.stdout))
        } else {
            Err(text(output.stderr))
        }
    }
}

// Verifies: RCV-016.
// Example: RCV-016/a.
#[tokio::test]
async fn a_foreign_program_pays_from_the_file_once_and_refuses_what_was_touched() {
    let grant = "GRANT USAGE ON SCHEMA watch TO wallet_recovery; \
                 GRANT SELECT ON ALL TABLES IN SCHEMA watch TO wallet_recovery";
    let mut scripts = BOOKS.to_vec();
    let rows = books();
    scripts.extend([rows.as_str(), grant]);
    let name = database(&scripts).await;
    let mut client = support::connect("wallet_recovery", &name).await;

    let all = wallets(&mut client, MADE).await.unwrap();
    assert_eq!(all.len(), 2, "only wallets");
    assert_eq!((all[0].balance, all[1].balance), (700, 300));
    // The movement of 1970 is older than 90 days, the false one is none.
    assert_eq!((all[0].moves.len(), all[1].moves.len()), (1, 1));
    let key = TestKey::new("continuity-2", 2);
    let file = write(CELL, MADE, &all, &key, &[7; 32]).unwrap();
    assert!(
        !file.windows(OWNER_A.len()).any(|w| w == OWNER_A.as_bytes()),
        "sealed"
    );

    let reader = Reader::new(&key);
    let paid = reader.read(&file, "paid", &[]).unwrap();
    let account = |n| uuid(n);
    let lines = [
        format!("pay {OWNER_A} ETB 700 {}", account(1)),
        format!("pay {OWNER_B} ETB 300 {}", account(2)),
        "total ETB 2 1000".to_owned(),
    ];
    assert_eq!(paid.lines().collect::<Vec<_>>(), lines);
    let again = reader.read(&file, "paid", &[]).unwrap_err();
    assert!(again.contains("paid out already"), "{again}");
    // A newer file of the same cell is not a second payout either.
    let newer = write(CELL, MADE + 1, &all, &key, &[7; 32]).unwrap();
    assert!(reader.read(&newer, "paid", &[]).is_err());

    let refused = |file: &[u8], more: &[&str], why: &str| {
        let said = reader.read(file, why, more).unwrap_err();
        assert!(said.contains("refused:"), "{why}: {said}");
    };
    for at in [0, 60, file.len() - 100, file.len() - 1] {
        let mut changed = file.clone();
        changed[at] ^= 1;
        refused(&changed, &[], "changed");
    }
    refused(&file[..file.len() - 1], &[], "shortened");
    refused(&[file.as_slice(), b"x"].concat(), &[], "lengthened");
    let old = TestKey::new("continuity-2", 3);
    let by_old = write(CELL, MADE, &all, &old, &[7; 32]).unwrap();
    refused(&by_old, &[], "old key");
    let other_name = TestKey::new("continuity-1", 2);
    let by_name = write(CELL, MADE, &all, &other_name, &[7; 32]).unwrap();
    refused(&by_name, &[], "old key name");
    let after = (MADE + 1).to_string();
    refused(&file, &["-not-before", &after], "old file");
    let elsewhere = write("cel_other", MADE, &all, &key, &[7; 32]).unwrap();
    refused(&elsewhere, &[], "other cell");
    let sealed_otherwise = write(CELL, MADE, &all, &key, &[8; 32]).unwrap();
    refused(&sealed_otherwise, &[], "other file key");
}

// Verifies: RCV-016.
#[test]
fn a_field_that_would_make_a_second_line_is_refused() {
    let wallet = wallet_recovery::continuity::Wallet {
        account: uuid(1),
        owner: "x 0\nwallet y".into(),
        currency: "ETB".into(),
        balance: 1,
        moves: Vec::new(),
    };
    let key = TestKey::new("continuity-2", 2);
    assert!(write(CELL, MADE, &[wallet], &key, &[7; 32]).is_err());
}
