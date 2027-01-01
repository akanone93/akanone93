// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `trust` as a running program with a stop to carry out, for the tests of faults.

use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use kit_contract::Module;
use kit_ids::PartyId;
use kit_testdb::TestDb;
use serde_json::json;

use crate::harness::{CAUSE, HOUSE, Installation, Running};
use crate::neighbour::Neighbour;
use crate::watch;

const PERSON: &str = "pty_01jv000000e00800000000000a";

/// `trust` with its database and the one neighbour that stops payments.
pub struct Scene {
    pub db: TestDb,
    pub installation: Installation,
    pub risk: Neighbour,
    _watch: Running,
}

/// The scene; `answer` is what `risk` does when it is asked for the n-th time.
pub async fn scene(answer: impl Fn(usize) + Send + Sync + 'static) -> Scene {
    let kit = [
        kit_request::PASS_MIGRATION,
        kit_record::RECORD_MIGRATION,
        kit_request::COPIES_MIGRATION,
        kit_program::applied::APPLIED_MIGRATION,
    ];
    let all: Vec<_> = kit.iter().chain(trust::MIGRATIONS).copied().collect();
    let db = TestDb::new(&all).await;
    let limit = "SELECT kit.set_record_limit('trust', 1000, 2000)";
    db.psql("postgres", &["BEGIN", CAUSE, limit, "COMMIT"])
        .unwrap();
    let binary = env!("CARGO_BIN_EXE_service");
    let installation = Installation::new(&db, Module::Trust, binary, HOUSE).await;
    let at = (&*installation.folder, &installation.authority);
    let asked = Arc::new(AtomicUsize::new(0));
    let risk = (Module::Risk, "wallet.v1.RiskService", risk::OPERATIONS);
    let risk = Neighbour::new(at, risk, move |_, _| {
        answer(asked.fetch_add(1, Ordering::SeqCst));
        json!({"effectiveFrom": "2026-12-01T10:00:00.000Z"})
    })
    .await;
    let folder = installation.folder.join("watch");
    let (kept, orders, key) = watch::serve(&db, &folder, &installation.authority);
    std::fs::write(installation.folder.join("keys/watch"), key).unwrap();
    let conf = installation.folder.join("service.conf");
    let before = std::fs::read_to_string(&conf).unwrap();
    let addresses = format!(
        "watch.address = {orders}\nrisk.address = {}\n",
        risk.address
    );
    std::fs::write(&conf, before + &addresses).unwrap();
    let key = format!("identity 04{}\n", "0a".repeat(64));
    std::fs::write(installation.folder.join("keys/lists"), key).unwrap();
    Scene {
        db,
        installation,
        risk,
        _watch: kept,
    }
}

impl Scene {
    /// A stop that is stored and not yet carried out.
    pub fn stop(&self) {
        let person = PERSON.parse::<PartyId>().unwrap().to_bytes();
        let person: String = person.iter().map(|b| format!("{b:02x}")).collect();
        let empty = format!("INSERT INTO trust.protection (party_id) VALUES ('{person}')");
        let stop = format!(
            "UPDATE trust.protection SET stop_state = 'active', stop_no = 1, stop_by = 'person',
             stop_channel = 'app', stop_reason = 'phone_lost',
             stop_at = transaction_timestamp() WHERE party_id = '{person}'"
        );
        let step = format!(
            "INSERT INTO trust.stop_step (party_id, stop_no, step) VALUES ('{person}', 1, 'payments')"
        );
        let all = ["BEGIN", CAUSE, &*empty, &*stop, &*step, "COMMIT"];
        self.db.psql("postgres", &all).unwrap();
    }

    pub fn state(&self) -> String {
        self.db.ask("SELECT state FROM trust.stop_step")
    }

    /// Another instance of the program with the same certificate and settings, but for these.
    pub fn instance(&self, name: &str, changed: &[(&str, String)]) -> Running {
        let conf = std::fs::read_to_string(self.installation.folder.join("service.conf")).unwrap();
        let mut file = String::new();
        for line in conf.lines() {
            let key = line.split(" = ").next().unwrap();
            let new = changed.iter().find(|(k, _)| *k == key);
            let line = new.map_or_else(|| line.to_owned(), |(k, v)| format!("{k} = {v}"));
            file.push_str(&line);
            file.push('\n');
        }
        let path = self.installation.folder.join(name);
        std::fs::write(&path, file).unwrap();
        let log = std::fs::File::create(self.installation.folder.join(format!("{name}.log")));
        let mut command = Command::new(env!("CARGO_BIN_EXE_service"));
        command.arg(path).env_clear();
        command
            .stdout(Stdio::null())
            .stderr(Stdio::from(log.unwrap()));
        Running(command.spawn().unwrap())
    }

    pub async fn until_done(&self, within: Duration) -> Duration {
        let begun = Instant::now();
        while self.state() != "done" {
            assert!(begun.elapsed() < within, "not within {within:?}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        begun.elapsed()
    }
}
