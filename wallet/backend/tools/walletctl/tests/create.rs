// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `walletctl` against an empty database server.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::disallowed_types,
    reason = "a failed step stops the test, which starts the program"
)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use aws_lc_rs::signature::KeyPair as _;
use cell_sim::release::{self, SIGNERS, hex, pair};
use kit_contract::Code;
use kit_db::{Cause, Database};
use kit_ids::{BusinessDate, BusinessZone, Clock as _, ClosingTime, MovementId};
use kit_ids::{SystemClock, SystemRandom};
use kit_money::{Currency, Money};
use kit_testdb::TestDb;
use ledger::{Ledger, LedgerPosting, LedgerPostingLine, LedgerSide};
use ledger::{OpenAccountRequest, PostRequest};

/// Where the server of the test listens.
fn address() -> String {
    let name = format!("wallet-testdb-{}", std::process::id());
    let out = Command::new("docker")
        .args(["port", &name, "5432/tcp"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    text.lines().next().unwrap().to_owned()
}

struct Site {
    db: TestDb,
    name: String,
    folder: PathBuf,
}

impl Site {
    async fn new(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        drop(std::fs::remove_dir_all(&folder));
        release::write(&folder.join("release")).unwrap();
        let site = Self {
            db: TestDb::new(&[]).await,
            name: name.to_owned(),
            folder,
        };
        let plan = release::plan(&address(), name, &site.folder).unwrap();
        std::fs::write(site.folder.join("cell.conf"), plan).unwrap();
        site
    }

    /// Exit code, output and what was said about a fault.
    fn call(&self, words: &[&str], file: &str) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_walletctl"))
            .args(words)
            .arg(self.folder.join(file))
            .env_clear()
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            out.status.code().unwrap(),
            text(out.stdout),
            text(out.stderr),
        )
    }

    fn create(&self) -> (i32, String, String) {
        self.call(&["cell", "create"], "cell.conf")
    }

    fn databases(&self) -> String {
        let asked = "SELECT count(*) FROM pg_database WHERE datname = ";
        self.db.ask(&format!("{asked}'{}'", self.name))
    }

    /// The answer of the database of the cell.
    fn ask(&self, question: &str) -> String {
        let server = format!("wallet-testdb-{}", std::process::id());
        let out = Command::new("docker")
            .args(["exec", &server, "psql", "-qAtX", "-v", "ON_ERROR_STOP=1"])
            .args(["-U", "postgres", "-d", &self.name, "-c", question])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    /// Changes rows as somebody does who came past every function and trigger.
    fn change(&self, statement: &str) {
        let off = "ALTER TABLE ledger.line DISABLE TRIGGER ALL";
        let on = off.replace("DISABLE", "ENABLE");
        self.ask(&format!("{off}; {statement}; {on}"));
    }

    fn write(&self, file: &str, content: impl AsRef<[u8]>) {
        std::fs::write(self.folder.join(file), content).unwrap();
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.folder.join(file)).unwrap()
    }
}

// Verifies: CFG-091.
// Example: CFG-091/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_set_up_is_continued_and_a_finished_cell_is_refused() {
    let site = Site::new("cell_a").await;
    // The keys cannot be written: the set-up stops after the databases were created.
    site.write("keys", "no folder");
    let (code, _, said) = site.create();
    assert_eq!(
        (code, said.trim()),
        (1, "the keys: a file cannot be written")
    );
    assert_eq!(site.databases(), "1");
    assert_eq!(site.ask("SELECT count(*) FROM config.release"), "0");
    std::fs::remove_file(site.folder.join("keys")).unwrap();
    let (code, told, said) = site.create();
    assert_eq!((code, &*said), (0, ""));
    // The second call found every migration of the first one.
    assert_eq!(told, "cell created: 0 migrations\n");
    let facts = "SELECT (SELECT count(*) FROM config.institution WHERE state = 'created') || ' ' \
        || (SELECT count(*) FROM config.release WHERE state = 'active') || ' ' \
        || (SELECT count(*) FROM config.cell)";
    assert_eq!(
        (site.databases(), site.ask(facts)),
        ("1".into(), "1 1 1".into())
    );
    let keys = (
        site.read("keys/engine/chain"),
        site.read("keys/public/lists"),
    );
    // The same code again, and another code for the same database.
    let (code, _, said) = site.create();
    assert_eq!(code, 1);
    assert!(said.starts_with("WLT-1567"), "{said}");
    let other = site.read("cell.conf").replace("bank-a", "bank-b");
    site.write("cell.conf", other);
    assert!(site.create().2.starts_with("WLT-1567"));
    assert_eq!(site.ask(facts), "1 1 1");
    let still = (
        site.read("keys/engine/chain"),
        site.read("keys/public/lists"),
    );
    assert_eq!(keys, still);
    private(&site);
}

/// Nobody but the owner reads a key.
fn private(site: &Site) {
    use std::os::unix::fs::PermissionsExt as _;
    for file in [
        "keys/engine/chain",
        "keys/staffing/list-key",
        "keys/people/persons",
    ] {
        let mode = std::fs::metadata(site.folder.join(file)).unwrap();
        assert_eq!(mode.permissions().mode() & 0o777, 0o600, "{file}");
    }
}

// A release that is changed, signed for another cell or by too few persons builds nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_release_that_does_not_hold_changes_nothing() {
    let site = Site::new("cell_b").await;
    let refused = |what: &str| {
        let (code, _, said) = site.create();
        assert_eq!(code, 1, "{what}");
        assert!(said.contains(what), "{what}: {said}");
        assert_eq!(site.databases(), "0", "{what}");
        release::write(&site.folder.join("release")).unwrap();
    };
    let changed = |file: &str, from: &str, to: &str| {
        let text = site.read(file);
        assert!(text.contains(from), "{file}");
        site.write(file, text.replacen(from, to, 1));
    };
    changed("release/trust", "loosen-wait 60", "loosen-wait 0");
    refused("trust: signature");
    changed("release/pack.json", "minor:ETB", "minor:RWF");
    refused("pack: signature");
    changed("release/base.json", "\"", " \"");
    refused("base: signature");
    changed("release/first.json", "\"amount\":500", "\"amount\":501");
    refused("signatures");
    changed("release/first.json", "{", "{\"more\":1,");
    refused("first.json");
    let alone = release::first(&SIGNERS[..1]).unwrap();
    site.write("release/first.json", release::first_file(&alone).unwrap());
    refused("signatures");
    let twice = release::first(&[SIGNERS[0], SIGNERS[0]]).unwrap();
    site.write("release/first.json", release::first_file(&twice).unwrap());
    refused("signatures");
    std::fs::remove_file(site.folder.join("release/trust.sig")).unwrap();
    refused("trust.sig");
    let plan = site.read("cell.conf");
    let of_other = plan.replace("cell.environment = test", "cell.environment = live");
    site.write("cell.conf", of_other);
    refused("trust: signature");
    let line = hex(pair(9).unwrap().public_key().as_ref());
    let own = hex(pair(release::RELEASE_LINE).unwrap().public_key().as_ref());
    site.write("cell.conf", plan.replace(&own, &line));
    refused("trust: signature");
    site.write(
        "cell.conf",
        plan.replace("cell.country = XV", "cell.country = XT"),
    );
    refused("the country");
    site.write("cell.conf", format!("{plan}cell.more = 1\n"));
    refused("the file is refused");
    let elsewhere = plan
        .replace("127.0.0.1", "192.0.2.1")
        .replace("0.0.0.0", "192.0.2.1");
    site.write("cell.conf", elsewhere);
    refused("must be on this machine");
    // A database that somebody else owns is not taken over.
    for made in [
        "CREATE ROLE stranger",
        "CREATE DATABASE cell_foreign OWNER stranger",
    ] {
        site.db.psql("postgres", &[made]).unwrap();
    }
    site.write(
        "cell.conf",
        plan.replace("database.name = cell_b", "database.name = cell_foreign"),
    );
    refused("is not of a cell");
}

/// The ledger of the site with the keys that the set-up has made.
fn ledger(site: &Site) -> (Database, Ledger) {
    let mut config = kit_db::Config::new();
    let plan = site.read("cell.conf");
    let listens = plan
        .lines()
        .find_map(|l| l.strip_prefix("database.address = "));
    let address: std::net::SocketAddr = listens.unwrap().parse().unwrap();
    config.host("127.0.0.1").port(address.port());
    config.user("engine").dbname(&site.name);
    let program = kit_db::Program {
        instance: "test-1".to_owned(),
        build: kit_db::Digest::new([9; 32]),
    };
    let database = Database::open(config, kit_db::NoTls, program, kit_testdb::LIMITS).unwrap();
    let settings = ledger::Settings::new(
        ledger::Chart::standard(),
        BusinessZone::parse("Etc/UTC").unwrap(),
        ClosingTime::parse("00:00").unwrap(),
    );
    let key = engine_part::Seal::read(&site.folder.join("keys/engine/chain")).unwrap();
    let ledger = Ledger::new(
        Arc::new(SystemClock),
        Arc::new(SystemRandom),
        Arc::new(Arc::new(settings)),
        Arc::new(ledger::EventOutbox),
    );
    (database, ledger.with_chain_key(Arc::new(key)))
}

/// Three journals between two accounts, sealed.
async fn history(site: &Site) {
    journals(site, [700, 20, 5]).await;
}

async fn journals(site: &Site, amounts: [i64; 3]) {
    let (database, ledger) = ledger(site);
    let mut context = kit_testdb::context(&database, "movement");
    let word = |text: &str| Code::parse(text).unwrap();
    let currency = Currency::parse("ETB").unwrap();
    let today: String = SystemClock.now().to_string().chars().take(10).collect();
    let today = BusinessDate::parse(&today).unwrap();
    let made = context.transaction(Cause::operation("ledger.Test"), async |tx| {
        while ledger.turn_day(tx, today).await?.is_some() {}
        let mut accounts = Vec::new();
        for code in ["1000", "4000"] {
            let request = OpenAccountRequest {
                code: word(code),
                currency,
                owner_ref: None,
                policy: None,
                overdraft_limit: None,
                busy: false,
            };
            accounts.push(ledger.open_account(tx, &request).await?.account.id);
        }
        for units in amounts {
            let line = |account_id, side| LedgerPostingLine {
                account_id,
                side,
                amount: Money::new(currency, units),
            };
            let posting = LedgerPosting {
                source_key: word(&format!("test{units}")),
                movement_id: MovementId::new(&SystemClock, &SystemRandom),
                rule: word("transfer:1"),
                kind: word("transfer"),
                reverses: None,
                business_date: None,
                value_date: None,
                lines: vec![
                    line(*accounts.first().unwrap(), LedgerSide::Debit),
                    line(*accounts.last().unwrap(), LedgerSide::Credit),
                ],
                captures: Vec::new(),
            };
            ledger.post(tx, &PostRequest { posting }).await?;
        }
        Ok::<_, ledger::Fault>(())
    });
    made.await.unwrap();
    assert_eq!(ledger.seal_next(&mut context).await.unwrap(), 3);
}

// Verifies: LED-064.
#[tokio::test(flavor = "multi_thread")]
async fn any_copy_is_proven_with_a_signed_result() {
    let site = Site::new("cell_c").await;
    assert_eq!(site.create().2, "");
    history(&site).await;
    let plan = site.read("cell.conf");
    let kept = [
        "cell.id",
        "database.address",
        "database.name",
        "keys.folder",
    ];
    let lines = plan
        .lines()
        .filter(|l| kept.iter().any(|k| l.starts_with(k)));
    let lines = lines.collect::<Vec<_>>().join("\n");
    site.write("prove.conf", &lines);
    let prove = |file: &str| site.call(&["ledger", "prove"], file);
    let (code, _, said) = prove("prove.conf");
    assert_eq!((code, said.trim()), (1, "the keys: the key of the proof"));
    site.write("keys/prove", format!("prover-1 {}\n", "21".repeat(32)));
    // Another machine has the public half of the chain key, not the key.
    std::fs::remove_file(site.folder.join("keys/engine/chain")).unwrap();
    let public = pair(0x21).unwrap().public_key().as_ref().to_vec();
    let (code, line, said) = prove("prove.conf");
    assert_eq!((code, &*said), (0, ""), "{line}");
    assert!(walletctl::verify(&line, &public), "{line}");
    assert!(line.contains(r#""result":"succeeded""#), "{line}");
    assert!(line.contains(r#""lastBlock":"1""#), "{line}");
    let other = pair(9).unwrap().public_key().as_ref().to_vec();
    assert!(!walletctl::verify(&line, &other));
    assert!(!walletctl::verify(
        &line.replace("succeeded", "failed"),
        &public
    ));
    // A backup, restored under another name, in which somebody has changed one line.
    let server = format!("wallet-testdb-{}", std::process::id());
    let restore = "createdb -U postgres -O wallet_owner cell_c_copy && \
        pg_dump -U postgres cell_c | psql -qX -v ON_ERROR_STOP=1 -U postgres -d cell_c_copy";
    let done = Command::new("docker")
        .args(["exec", &server, "sh", "-c", restore])
        .output();
    let done = done.unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    site.write("copy.conf", lines.replace("= cell_c", "= cell_c_copy"));
    let (code, line, said) = prove("copy.conf");
    assert_eq!((code, &*said), (0, ""), "{line}");
    assert!(walletctl::verify(&line, &public), "{line}");
    let copy = Site {
        name: "cell_c_copy".to_owned(),
        ..site
    };
    copy.change("UPDATE ledger.line SET amount = amount + 1 WHERE amount = 20 AND side = 'debit'");
    let (code, line, _) = copy.call(&["ledger", "prove"], "copy.conf");
    assert_eq!(code, 2, "{line}");
    assert!(walletctl::verify(&line, &public), "{line}");
    assert!(line.contains(r#""result":"failed""#), "{line}");
}

// A database is only ever brought forward, and only that of a finished cell.
#[tokio::test(flavor = "multi_thread")]
async fn a_finished_cell_is_migrated_and_nothing_else() {
    let site = Site::new("cell_d").await;
    let plan = site.read("cell.conf");
    let kept = [
        "cell.id",
        "database.address",
        "database.name",
        "keys.folder",
    ];
    let lines = plan.lines();
    let lines = lines.filter(|line| kept.iter().any(|key| line.starts_with(key)));
    site.write("short.conf", lines.collect::<Vec<_>>().join("\n"));
    let migrate = || site.call(&["cell", "migrate"], "short.conf");
    let (code, _, said) = migrate();
    assert_eq!(code, 1, "{said}");
    assert_eq!(site.databases(), "0", "nothing is created by it");
    // The set-up stops before its end: that is no cell yet.
    site.write("keys", "no folder");
    assert_eq!(site.create().0, 1);
    let (code, _, said) = migrate();
    assert_eq!(
        (code, said.contains("no finished cell")),
        (1, true),
        "{said}"
    );
    std::fs::remove_file(site.folder.join("keys")).unwrap();
    assert_eq!(site.create().2, "");
    let (code, told, said) = migrate();
    assert_eq!((code, &*said), (0, ""));
    assert_eq!(told, "cell migrated: 0 migrations\n");
    // A database of a later program, or one whose file was edited, is refused.
    site.ask(
        "ALTER TABLE kit.migrations DISABLE TRIGGER ALL; UPDATE kit.migrations \
         SET hash = sha256('other') WHERE number = (SELECT max(number) FROM kit.migrations)",
    );
    let (code, _, said) = migrate();
    assert_eq!(code, 1);
    assert!(said.starts_with("the database:"), "{said}");
}

/// A statement with these entries: side, hundredths and our reference.
fn camt(number: u32, opening: i64, entries: &[(&str, i64, &str)]) -> String {
    let amount = |units: i64| format!("{}.{:02}", units / 100, units % 100);
    let side = |units: i64| if units < 0 { "DBIT" } else { "CRDT" };
    let (mut closing, mut lines) = (opening, String::new());
    for (side, units, name) in entries {
        closing += if *side == "DBIT" { -units } else { *units };
        let amount = amount(*units);
        write!(
            lines,
            "<Ntry><Amt Ccy=\"ETB\">{amount}</Amt><CdtDbtInd>{side}</CdtDbtInd><Sts><Cd>BOOK</Cd>\
             </Sts><BookgDt><Dt>2027-01-02</Dt></BookgDt><AcctSvcrRef>B-{name}</AcctSvcrRef>\
             <NtryDtls><TxDtls><Refs><EndToEndId>{name}</EndToEndId></Refs></TxDtls></NtryDtls>\
             </Ntry>"
        )
        .unwrap();
    }
    let balance = |code: &str, units: i64| {
        format!(
            "<Bal><Tp><CdOrPrtry><Cd>{code}</Cd></CdOrPrtry></Tp><Amt Ccy=\"ETB\">{}</Amt>\
             <CdtDbtInd>{}</CdtDbtInd><Dt><Dt>2027-01-02</Dt></Dt></Bal>",
            amount(units.abs()),
            side(units)
        )
    };
    let balances = [balance("OPBD", opening), balance("CLBD", closing)].concat();
    format!(
        "<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.08\"><BkToCstmrStmt><Stmt>\
         <Id>S{number}</Id><LglSeqNb>{number}</LglSeqNb><Acct><Id><Othr><Id>XT001</Id></Othr></Id>\
         </Acct>{balances}{lines}</Stmt></BkToCstmrStmt></Document>"
    )
}

// Verifies: RCV-013.
#[tokio::test(flavor = "multi_thread")]
async fn the_books_of_any_copy_are_compared_with_the_statements_of_the_banks() {
    let site = Site::new("cell_o").await;
    assert_eq!(site.create().2, "");
    let crossing = |n: u32, side: &str, units: i64| {
        site.ask(&format!(
            "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL); \
             INSERT INTO settlement.crossing (cause_id, source, movement_id, side, amount, currency, \
             expected, expected_currency, request_key, business_date, sent_at, ends_at, state, \
             customer_paid) VALUES (kit.current_cause(), 'bank-a', 'mov_{n:026}', '{side}', {units}, 'ETB', \
             {units}, 'ETB', 'K{n}', '2027-01-02', '2027-01-02T08:00:00Z', \
             '2027-01-02T09:00:00Z', 'completed', true)"
        ));
    };
    crossing(1, "debit", 500);
    crossing(2, "credit", 900);
    let plan = site.read("cell.conf");
    let kept = [
        "cell.id",
        "database.address",
        "database.name",
        "keys.folder",
    ];
    let lines = plan.lines();
    let lines = lines.filter(|l| kept.iter().any(|k| l.starts_with(k)));
    let mut lines: Vec<String> = lines.map(str::to_owned).collect();
    let folder = site.folder.join("statements");
    std::fs::create_dir(&folder).unwrap();
    lines.extend([
        format!("statements.folder = {}", folder.display()),
        format!(
            "statements.accounts = {}",
            site.folder.join("accounts").display()
        ),
        "statements.from = 2027-01-01T00:00:00.000Z".to_owned(),
        "statements.until = 2027-01-03T00:00:00.000Z".to_owned(),
    ]);
    site.write("compare.conf", lines.join("\n"));
    site.write("keys/prove", format!("prover-1 {}\n", "21".repeat(32)));
    site.write("accounts", "XT001 bank-a\n");
    let compare = || site.call(&["cell", "compare"], "compare.conf");
    // A bank that says nothing agrees with nothing.
    assert_eq!(compare().0, 1);

    site.write("statements/1", camt(1, 0, &[("CRDT", 900, "K2")]));
    site.write("statements/2", camt(2, 900, &[("DBIT", 500, "K1")]));
    let (code, line, said) = compare();
    assert_eq!((code, said.as_str()), (0, ""), "{line}");
    let public = pair(0x21).unwrap().public_key().as_ref().to_vec();
    assert!(line.contains("\"result\":\"agrees\""), "{line}");
    assert!(
        !walletctl::verify(&line, &public),
        "it is no proof of the ledger"
    );

    // Money that left and that the restored books do not know.
    let more = [("DBIT", 500, "K1"), ("DBIT", 70, "K3")];
    site.write("statements/2", camt(2, 900, &more));
    let (code, line, _) = compare();
    assert_eq!(code, 2);
    assert!(
        line.contains("\"kind\":\"left_without_movement\""),
        "{line}"
    );
    assert!(line.contains("\"shown\":\"-70\""), "{line}");
    assert!(!line.contains("missing_outside"), "{line}");

    // The second statement is missing; then one of a bank that nobody has registered.
    std::fs::remove_file(folder.join("2")).unwrap();
    let (code, line, _) = compare();
    assert_eq!(code, 2);
    assert!(line.contains("missing_outside"), "{line}");
    site.write("accounts", "XT002 bank-a\n");
    let (code, _, said) = compare();
    assert_eq!(code, 1);
    assert!(said.contains("not in the list"), "{said}");
}

// Verifies: RCV-013 (F, S).
#[tokio::test(flavor = "multi_thread")]
async fn an_empty_cell_is_built_tested_and_thrown_away() {
    let site = Site::new("cell_e_prepared").await;
    let prepare = || site.call(&["cell", "prepare"], "cell.conf");
    let (code, _, said) = prepare();
    assert_eq!((code, said.trim()), (1, "the keys: the key of the proof"));
    std::fs::create_dir_all(site.folder.join("keys")).unwrap();
    site.write("keys/prove", format!("prover-1 {}\n", "21".repeat(32)));
    let public = pair(0x21).unwrap().public_key().as_ref().to_vec();
    // An earlier night was stopped in the middle.
    site.db
        .psql(
            "postgres",
            &["CREATE DATABASE cell_e_prepared OWNER wallet_owner"],
        )
        .unwrap();
    for _ in 0..2 {
        let (code, line, said) = prepare();
        assert_eq!((code, &*said), (0, ""), "{line}");
        let told: serde_json::Value = serde_json::from_str(&line).unwrap();
        let result = &told.get("result").unwrap();
        assert_eq!(result["result"], "succeeded");
        let checks = result["checks"].as_object().unwrap();
        assert_eq!(checks.len(), 6);
        assert!(checks.values().all(|holds| holds == true), "{line}");
        assert!(result["migrations"].as_u64().unwrap() > 100);
        let mut signed = b"wallet-cell-prepared-v1\n".to_vec();
        signed.extend(configuration::json::canonical(result).into_bytes());
        let signature =
            kit_program::part::hex(told.get("signature").unwrap().as_str().unwrap()).unwrap();
        let key =
            aws_lc_rs::signature::UnparsedPublicKey::new(&aws_lc_rs::signature::ED25519, &public);
        key.verify(&signed, &signature).unwrap();
        // Nothing of it is left, and the key of the procedure is.
        assert_eq!(site.databases(), "0");
        assert!(!site.folder.join("keys/cell_e_prepared").exists());
        assert!(site.folder.join("keys/prove").exists());
    }
}

// Verifies: RCV-013 (S). No cell that somebody uses is ever thrown away.
#[tokio::test(flavor = "multi_thread")]
async fn a_cell_in_use_is_never_taken_for_a_prepared_one() {
    let site = Site::new("cell_f_prepared").await;
    assert_eq!(site.create().2, "");
    site.write("keys/prove", format!("prover-1 {}\n", "21".repeat(32)));
    history(&site).await;
    let booked = site.ask("SELECT count(*) FROM ledger.journal");
    assert_ne!(booked, "0");
    let (code, _, said) = site.call(&["cell", "prepare"], "cell.conf");
    assert_eq!(code, 1);
    assert!(said.contains("is in use"), "{said}");
    assert_eq!(site.ask("SELECT count(*) FROM ledger.journal"), booked);
    // A cell under its usual name is refused before anybody is asked.
    let plan = site.read("cell.conf");
    site.write("cell.conf", plan.replace("cell_f_prepared", "cell_f"));
    let (code, _, said) = site.call(&["cell", "prepare"], "cell.conf");
    assert_eq!(code, 1);
    assert!(said.contains("must end with _prepared"), "{said}");
    // And one that belongs to somebody else stays as well.
    site.write(
        "cell.conf",
        plan.replace("cell_f_prepared", "other_prepared"),
    );
    site.db
        .psql("postgres", &["CREATE DATABASE other_prepared"])
        .unwrap();
    assert_eq!(site.call(&["cell", "prepare"], "cell.conf").0, 1);
    let there = "SELECT count(*) FROM pg_database WHERE datname = 'other_prepared'";
    assert_eq!(site.db.ask(there), "1");
}

/// A database server of its own with an archive of its log, and the folder that it shares with
/// this machine at the same path.
struct Own {
    container: String,
    folder: PathBuf,
    port: u16,
}

impl Drop for Own {
    fn drop(&mut self) {
        let end = ["rm", "-f", &self.container];
        drop(Command::new("docker").args(end).output());
    }
}

impl Own {
    /// Runs in the container as this user and answers whether it held, with its output.
    fn run(&self, user: &str, script: &str) -> (bool, String) {
        let out = Command::new("docker")
            .args(["exec", "-u", user, &self.container, "sh", "-c", script])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        let said = String::from_utf8_lossy(&out.stderr);
        if !out.status.success() {
            eprintln!("{said}");
        }
        (out.status.success(), text)
    }

    fn done(&self, user: &str, script: &str) -> String {
        let (held, text) = self.run(user, script);
        assert!(held, "{script}");
        text
    }

    fn start(folder: &Path) -> Self {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let own = Self {
            container: format!("wallet-restore-{}", std::process::id()),
            folder: folder.to_owned(),
            port,
        };
        let shared = format!("{0}:{0}", folder.display());
        let listens = format!("127.0.0.1:{port}:{port}");
        let out = Command::new("docker")
            .args(["run", "-d", "--rm", "--init", "--name", &own.container])
            .args(["-v", &shared, "-p", &listens, "--entrypoint", "sleep"])
            .args(["postgres:18-alpine", "infinity"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let at = folder.display();
        own.done(
            "root",
            &format!(
                "mkdir {at}/orig {at}/log {at}/base && chown postgres {at}/orig {at}/log \
                 {at}/base && chmod 755 {at}"
            ),
        );
        own.done(
            "postgres",
            &format!(
                "initdb -D {at}/orig -U postgres --auth=trust >/dev/null && \
                 echo 'host all all all trust' >> {at}/orig/pg_hba.conf && \
                 printf \"listen_addresses = '*'\\nfsync = off\\n\" >> {at}/orig/postgresql.conf"
            ),
        );
        own.original();
        own.programs();
        own
    }

    fn original(&self) {
        let (at, port) = (self.folder.display(), self.port);
        self.done(
            "postgres",
            &format!(
                "pg_ctl -D {at}/orig -w -l {at}/orig/server.log -o \"-p {port} -c \
                 archive_mode=on -c archive_command='cp %p {at}/log/%f'\" start >/dev/null"
            ),
        );
    }

    fn stop(&self, place: &str) {
        let at = self.folder.display();
        let stop = format!("pg_ctl -D {at}/{place} -w -m fast stop >/dev/null");
        self.done("postgres", &stop);
    }

    /// The programs of the server, as the plan of a restore names their folder.
    fn programs(&self) {
        use std::os::unix::fs::PermissionsExt as _;
        let name = &self.container;
        let docker = "/usr/bin/docker exec";
        let bin = self.folder.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let control = format!(
            "#!/bin/sh\n{docker} -u root {name} chown -R postgres \"$2\" &&\n\
             exec {docker} -u postgres {name} pg_ctl \"$@\"\n"
        );
        let verify = format!("#!/bin/sh\nexec {docker} -u root {name} pg_verifybackup \"$@\"\n");
        let server = format!("#!/bin/sh\nexec {docker} -u root {name} postgres \"$@\"\n");
        let programs = [
            ("pg_ctl", control),
            ("pg_verifybackup", verify),
            ("postgres", server),
        ];
        for (program, text) in programs {
            let file = bin.join(program);
            std::fs::write(&file, text).unwrap();
            std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    /// A first record in a chain of `staff`, as a program of a part writes it.
    fn recorded(&self, database: &str) {
        let zeros = "A".repeat(43);
        let sql = format!(
            "BEGIN; SELECT kit.open_cause('walletctl', sha256('walletctl'), \
             'config.CreateCell', '\\x00000000000000000000000000000001', sha256('test'), 'release-line', NULL, NULL); \
             INSERT INTO staff.kit_chains (chain, part, seq, hash, sent) \
             VALUES ('test', 'staff', 0, decode(repeat('00', 32), 'hex'), 0); \
             INSERT INTO staff.kit_records (chain, seq, kind, entry) VALUES \
             ('test', 1, 'start', \
             '{{\"seq\":1,\"prev\":\"{zeros}\",\"body\":\"{{\\\"kind\\\":\\\"start\\\"}}\"}}'); COMMIT;"
        );
        std::fs::write(self.folder.join("record.sql"), sql).unwrap();
        let (at, port) = (self.folder.display(), self.port);
        self.done(
            "postgres",
            &format!(
                "psql -qX -v ON_ERROR_STOP=1 -U postgres -p {port} -d {database} -f {at}/record.sql"
            ),
        );
    }

    fn now(&self) -> String {
        let asked = "SELECT to_char(clock_timestamp() AT TIME ZONE 'UTC', \
            'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')";
        let port = self.port;
        self.done(
            "postgres",
            &format!("psql -qAtX -p {port} -c \"{}\"", asked.replace('"', "\\\"")),
        )
    }
}

// Verifies: RCV-013.
#[tokio::test(flavor = "multi_thread")]
async fn a_minute_is_restored_into_an_empty_place_proven_and_kept_closed() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("restore");
    drop(std::fs::remove_dir_all(&folder));
    release::write(&folder.join("release")).unwrap();
    let own = Own::start(&folder);
    let site = Site {
        db: TestDb::new(&[]).await,
        name: "cell_r".to_owned(),
        folder: folder.clone(),
    };
    let listens = format!("127.0.0.1:{}", own.port);
    let plan = release::plan(&listens, "cell_r", &folder).unwrap();
    site.write("cell.conf", plan);
    assert_eq!(site.create().2, "");
    site.write("keys/prove", format!("prover-1 {}\n", "21".repeat(32)));
    history(&site).await;
    let (at, port) = (folder.display(), own.port);
    own.done(
        "postgres",
        &format!("pg_basebackup -D {at}/base -U postgres -p {port} -X stream -c fast"),
    );
    let shared = format!(
        "cell.id = {}\ndatabase.address = {listens}\ndatabase.name = cell_r\n\
         keys.folder = {at}/keys\n",
        release::CELL
    );
    stated_of(&own, &site, &shared);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let minute = own.now();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    journals(&site, [3, 4, 6]).await;

    let wanted = |name: &str, base: &str, log: &str, minute: &str| {
        let text = format!(
            "{shared}restore.base = {at}/{base}\nrestore.log = {at}/{log}\n\
             restore.place = {at}/{name}\nrestore.minute = {minute}\n\
             restore.programs = {at}/bin\nrestore.statement = {at}/numbers\n"
        );
        site.write(&format!("{name}.conf"), text);
        site.call(&["cell", "restore"], &format!("{name}.conf"))
    };
    // The old cell still runs: nothing is built over it.
    let (code, _, said) = wanted("new", "base", "log", &minute);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("another database runs"), "{said}");
    own.stop("orig");
    let (code, _, said) = wanted("orig", "base", "log", &minute);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("not empty"), "{said}");

    let (code, line, said) = wanted("new", "base", "log", &minute);
    assert_eq!((code, &*said), (0, ""), "{line}");
    assert!(line.contains(r#""result":"proven""#), "{line}");
    // The journals up to the minute, and nobody else signs in.
    let count = format!("psql -qAtX -p {port} -d cell_r -c 'SELECT count(*) FROM ledger.journal'");
    assert_eq!(
        own.done("postgres", &format!("{count} -U wallet_owner")),
        "3"
    );
    for user in ["postgres", "staff"] {
        assert!(
            !own.run("postgres", &format!("{count} -U {user}")).0,
            "{user}"
        );
    }
    opened(&own, || wanted("new", "base", "log", &minute));

    // A wrong minute, a missing piece of the log, a changed file and a changed statement.
    let not_proven = |name: &str, base: &str, log: &str, minute: &str, why: &str| {
        let (code, line, said) = wanted(name, base, log, minute);
        assert_eq!((code, &*said), (2, ""), "{name}: {line}");
        assert!(line.contains(why), "{name}: {line}");
        let status = format!("pg_ctl -D {at}/{name} status >/dev/null");
        assert!(!own.run("postgres", &status).0, "{name} runs");
    };
    let early = "2020-01-01T00:00:00.000Z";
    not_proven("early", "base", "log", early, "before the backup was done");
    let late = "2099-01-01T00:00:00.000Z";
    not_proven("late", "base", "log", late, "does not reach the minute");
    own.done("root", &format!("mkdir {at}/short && chmod 755 {at}/short"));
    not_proven("gap", "base", "short", &minute, "does not reach the minute");
    own.done(
        "root",
        &format!("cp -a {at}/base {at}/changed && echo x >> {at}/changed/PG_VERSION"),
    );
    not_proven("bent", "changed", "log", &minute, "changed");
    // Settings of the backup that the manifest check does not look at.
    own.done(
        "root",
        &format!(
            "cp -a {at}/base {at}/set && echo \"hba_file = '/tmp/open'\" \
             >> {at}/set/postgresql.auto.conf"
        ),
    );
    not_proven(
        "settled",
        "set",
        "log",
        &minute,
        "not the one of the statement",
    );
    let statement = site.read("numbers");
    site.write("numbers", statement.replacen('0', "1", 1));
    not_proven("stated", "base", "log", &minute, "statement");
    site.write("numbers", statement);

    // The report of what lies after the minute, from the preserved old cell.
    reported(&own, &site, &shared, &minute);
}

/// What the backup states, written right after it.
fn stated_of(own: &Own, site: &Site, shared: &str) {
    let at = own.folder.display();
    site.write(
        "numbers.conf",
        format!("{shared}numbers.manifest = {at}/base/backup_manifest\n"),
    );
    // A cell without any record states nothing, and nothing is proven by it.
    let (code, _, said) = site.call(&["cell", "numbers"], "numbers.conf");
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("none or too many"), "{said}");
    own.recorded("cell_r");
    let (code, numbers, said) = site.call(&["cell", "numbers"], "numbers.conf");
    assert_eq!((code, &*said), (0, ""));
    site.write("numbers", &numbers);
}

/// A repeat proves again; no replication is admitted; an opened cell is left as it is.
fn opened(own: &Own, again: impl Fn() -> (i32, String, String)) {
    let (at, port) = (own.folder.display(), own.port);
    let (code, line, _) = again();
    assert_eq!(code, 0, "{line}");
    let read = format!("psql -qAtX -p {port} -d cell_r -U wallet_owner");
    let replication = format!("{read} 'replication=database' -c 'IDENTIFY_SYSTEM'");
    assert!(!own.run("postgres", &replication).0);
    // A cell that somebody has opened is neither touched nor stopped.
    own.done("root", &format!("sed -i 1d {at}/new/pg_hba.conf"));
    let (code, _, said) = again();
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("was opened"), "{said}");
    assert!(
        own.run("postgres", &format!("pg_ctl -D {at}/new status >/dev/null"))
            .0
    );
    own.stop("new");
}

fn reported(own: &Own, site: &Site, shared: &str, minute: &str) {
    own.original();
    site.write("replay.conf", format!("{shared}replay.minute = {minute}\n"));
    let (code, line, said) = site.call(&["cell", "replay"], "replay.conf");
    assert_eq!((code, &*said), (0, ""), "{line}");
    for amount in ["3", "4", "6"] {
        let told = format!(r#""amount":"{amount}""#);
        assert!(line.contains(&told), "{line}");
    }
    assert!(!line.contains(r#""amount":"700""#), "{line}");
    assert!(line.contains(r#""proof":"proven""#), "{line}");
    own.stop("orig");
}

/// A program of a part: it says on `/readyz` that it is ready, or ends at once.
fn build_of(folder: &Path, port: u16, mark: u8, ready: bool) -> String {
    let www = folder.join("www").display().to_string();
    let text = if ready {
        format!(
            "#!/bin/sh\n# {mark}\nexec /usr/bin/python3 -I -m http.server {port} \
             --bind 127.0.0.1 --directory {www}\n"
        )
    } else {
        format!("#!/bin/sh\n# {mark}\nexit 1\n")
    };
    let sum = hex(aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, text.as_bytes()).as_ref());
    std::fs::write(folder.join("builds").join(&sum), text).unwrap();
    sum
}

// Verifies: RCV-013.
#[test]
fn only_an_approved_build_replaces_a_program_and_only_a_ready_one_stays() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("parts");
    drop(std::fs::remove_dir_all(&folder));
    for made in ["builds", "www"] {
        std::fs::create_dir_all(folder.join(made)).unwrap();
    }
    std::fs::write(folder.join("www/readyz"), "{}").unwrap();
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let first = build_of(&folder, port, 1, true);
    let second = build_of(&folder, port, 2, true);
    let broken = build_of(&folder, port, 3, false);
    let list = format!("list 2\nservice 1 {first}\nservice 2 {second}\nservice 3 {broken}\n");
    let line = pair(release::RELEASE_LINE).unwrap();
    let publish = |list: &str| {
        let signed = format!("wallet-approved-builds-v1\n{list}");
        std::fs::write(folder.join("builds/approved"), list).unwrap();
        let signature = hex(line.sign(signed.as_bytes()).as_ref());
        std::fs::write(folder.join("builds/approved.sig"), signature).unwrap();
    };
    publish(&list);
    let at = folder.display();
    let call = |word: &str, build: &str| {
        let text = format!(
            "part.name = service\npart.program = {at}/program\npart.config = {at}/part.conf\n\
             part.builds = {at}/builds\npart.digest = {build}\npart.health = 127.0.0.1:{port}\n\
             part.wait = 20\nrelease.key = {}\n",
            hex(line.public_key().as_ref())
        );
        std::fs::write(folder.join("change.conf"), text).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_walletctl"))
            .args(["part", word])
            .arg(folder.join("change.conf"))
            .env_clear()
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            out.status.code().unwrap(),
            text(out.stdout),
            text(out.stderr),
        )
    };
    let running = || std::fs::read_to_string(folder.join("program.running")).unwrap();
    let (code, told, said) = call("replace", &first);
    assert_eq!((code, &*said), (0, ""), "{told}");
    assert!(told.starts_with("part replace: proven"), "{told}");
    let instance = running();
    assert_eq!(call("replace", &first).0, 0);
    assert_eq!(running(), instance);
    assert_eq!(call("replace", &second).0, 0);
    let (code, _, said) = call("replace", &first);
    assert_eq!(code, 1);
    assert!(said.contains("only a rollback"), "{said}");
    let (code, _, said) = call("rollback", &broken);
    assert_eq!(code, 1);
    assert!(said.contains("earlier approved build"), "{said}");
    assert_eq!(call("rollback", &first).0, 0);
    assert!(running().trim_end().ends_with(&first));
    let (code, told, _) = call("replace", &broken);
    assert_eq!(code, 2, "{told}");
    assert!(
        told.contains("the build of before is ready again"),
        "{told}"
    );
    assert!(running().trim_end().ends_with(&first));
    assert!(call("replace", &"0".repeat(64)).2.contains("not approved"));
    std::fs::write(folder.join("builds/approved"), format!("{list}\n")).unwrap();
    assert!(call("replace", &second).2.contains("not signed"));
    // An older list, with a good signature, would bring a withdrawn build back.
    publish(&list.replacen("list 2", "list 1", 1));
    assert!(call("rollback", &first).2.contains("older than one"));
    // The running build is withdrawn: only the newest one may follow it, and no older one.
    let mine = format!("service 1 {first}\n");
    publish(&list.replacen("list 2", "list 3", 1).replace(&mine, ""));
    assert!(call("replace", &second).2.contains("only a rollback"));
    assert!(running().trim_end().ends_with(&first));
    let id = running().split_whitespace().next().unwrap().to_owned();
    let ended = Command::new("kill").arg(id).status().unwrap();
    assert!(ended.success());
}
