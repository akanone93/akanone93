// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The real programs `wallet-watch`, `staff-access` and `staff-configuration`: a member of
//! staff signs in with a security key made here, calls another program with the pass, the watch
//! stops the key, and within 5 s the next call and the next sign-in are refused.

#![allow(
    unreachable_pub,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::too_many_lines,
    clippy::format_collect,
    clippy::similar_names,
    reason = "a failed step stops the test; the test starts programs and keeps its own state; the shapes are known and small; one story is told from start to end"
)]

#[path = "../../../kit/program/tests/all/authority.rs"]
mod authority;
#[path = "release/grants.rs"]
mod grants;
mod release;
#[path = "release/wire.rs"]
mod wire;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant as Timer};

use authority::Authority;
use aws_lc_rs::signature::ECDSA_P256_SHA256_ASN1_SIGNING;
use kit_contract::Module;
use kit_db::Limits;
use kit_flow::Boundaries;
use kit_ids::CellId;
use kit_program::applied::APPLIED_MIGRATION;
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, Home, PASS_MIGRATION, Part};
use kit_testdb::TestDb;
use proofs::Env;
use wire::{Cell, Running, Signer, free_port, pass, sign_in};

const CELL: &str = "cel_01m8qedc00e008000000000001";
const INSTITUTION: &str = "ins_01m8qedc00e008000000000001";
const RELYING: &str = "wallet.example";
const PORTAL: &str = "https://ops.wallet.example";
const CREDENTIAL: &[u8] = b"the-security-key";
const STAFF_SERVICE: &str = "wallet.v1.StaffService";
const CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'staff.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";

fn home(part: Part) -> Home {
    Home {
        cell: CellId::parse(CELL).unwrap(),
        env: Env::Test,
        part,
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn encode(bytes: &[u8], signs: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let pool = (0..3).fold(0_u32, |pool, at| {
            (pool << 8) | u32::from(chunk.get(at).copied().unwrap_or(0))
        });
        for at in 0..=chunk.len() {
            out.push(char::from(signs[(pool >> (18 - 6 * at) & 63) as usize]));
        }
    }
    out
}

fn url(bytes: &[u8]) -> String {
    encode(
        bytes,
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_",
    )
}

fn base64(bytes: &[u8]) -> String {
    let mut text = encode(
        bytes,
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
    );
    while !text.len().is_multiple_of(4) {
        text.push('=');
    }
    text
}

fn from_base64(text: &str) -> Vec<u8> {
    let signs = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut pool, mut bits, mut out) = (0_u32, 0, Vec::new());
    for c in text.trim_end_matches('=').chars() {
        pool = ((pool << 6) | signs.find(c).unwrap() as u32) & 0xFFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((pool >> bits) as u8);
        }
    }
    out
}

/// Calls until the status is `wanted`, which has to happen within 5 s.
async fn within<F: Future<Output = u16>>(wanted: u16, mut call: impl FnMut() -> F) -> u16 {
    let from = Timer::now();
    loop {
        let status = call().await;
        if status == wanted || from.elapsed() > Duration::from_secs(5) {
            return status;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn run(db: &TestDb, statements: &str) {
    db.psql("postgres", &["BEGIN", CAUSE, statements, "COMMIT"])
        .unwrap();
}

/// The database of the watch, in a schema of its own.
fn watch_schema(db: &TestDb) {
    db.psql(
        "postgres",
        &["CREATE ROLE wallet_watch LOGIN; CREATE ROLE wallet_tap LOGIN REPLICATION"],
    )
    .unwrap();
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
        let sql = std::fs::read_to_string(file).unwrap();
        db.psql("postgres", &[&sql]).unwrap();
    }
}

/// A person of the staff with one security key. The program has no way yet from the first list
/// to persons, so the rows are written as the tests of the module write them.
fn person(db: &TestDb, security_key: &[u8]) {
    let staff = "00000000-0000-7000-8000-000000000011";
    let other = "00000000-0000-7000-8000-0000000000";
    run(db, "SELECT kit.set_record_limit('staff', 1000, 2000)");
    run(
        db,
        &format!(
            "INSERT INTO staff.person (id, name_sealed, work_email_sealed, work_phone_sealed, \
             unit, place, person_group, state, invited_by, invited_with) VALUES ('{staff}', \
             '\\x01', '\\x01', '\\x01', 'finance', 'office', 'cell', 'invited', '{other}01', \
             '{other}02')"
        ),
    );
    let thumbprint = proofs::PersonKey::new(security_key).unwrap().thumbprint();
    run(
        db,
        &format!(
            "INSERT INTO staff.credential (id, person_id, credential_id, public_key, thumbprint, \
             model, kind, state, approved_by) VALUES ('{other}21', '{staff}', '\\x{}', '\\x{}', \
             '\\x{}', 'model-one', 'security_key', 'active', '{other}01')",
            hex(CREDENTIAL),
            hex(security_key),
            hex(thumbprint.as_bytes())
        ),
    );
    // The second key of the person, which is not used.
    run(
        db,
        &format!(
            "INSERT INTO staff.credential (id, person_id, credential_id, public_key, thumbprint, \
             model, kind, state, approved_by) VALUES ('{other}22', '{staff}', '\\x02', \
             decode(repeat('02', 65), 'hex'), decode(repeat('02', 32), 'hex'), 'model-one', \
             'security_key', 'active', '{other}01')"
        ),
    );
    run(db, "UPDATE staff.person SET state = 'active'");
    // The institution has said, in a signed version that the module keeps, that it requires no
    // managed computers; nothing in this build brings such a version to the program.
    run(
        db,
        "INSERT INTO staff.setting (number, body) VALUES (1, 'staff.managedComputers=optional')",
    );
}

fn built(folder: &str, target: Option<&Path>, package: &str) {
    let mut cargo = Command::new(env!("CARGO"));
    cargo
        .args(["build", "--quiet", "--offline", "-p", package])
        .current_dir(folder);
    if let Some(target) = target {
        cargo.arg("--target-dir").arg(target);
    }
    assert!(cargo.status().unwrap().success(), "{package}");
}

// Verifies: STF-001, STF-002, STF-003, SAF-030, PRF-010.
// Verifies: SCR-034, STF-020, STF-021.
// Example: STF-020/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_member_of_staff_signs_in_and_a_stopped_key_is_refused_everywhere() {
    let kit = [
        PASS_MIGRATION,
        RECORD_MIGRATION,
        COPIES_MIGRATION,
        APPLIED_MIGRATION,
    ];
    let own = [staff::MIGRATIONS, configuration::MIGRATIONS].concat();
    let migrations: Vec<_> = kit.into_iter().chain(own).collect();
    let db = TestDb::new(&migrations).await;
    watch_schema(&db);
    let security_key = Signer::with(&ECDSA_P256_SHA256_ASN1_SIGNING);
    let (browser, lists, tokens, watch) =
        (Signer::new(), Signer::new(), Signer::new(), Signer::new());
    person(&db, &security_key.public());
    let administration = grants::Administration::new(&security_key);
    administration.first_administrators(&db, &["staff", "config"]);
    release::seed(&db);
    let limits = Limits {
        connections: 2,
        statement: Duration::from_secs(5),
        lock_wait: Duration::from_secs(2),
    };
    let mut ctx = kit_testdb::context(&db.open("staff", limits), "stf_1");
    staff::add_token_key(
        &mut ctx,
        &Boundaries::default(),
        "staff-1",
        &tokens.public(),
    )
    .await
    .unwrap();
    // Every part has known the key for the overlap already.
    // The database stamps the time of listing itself, so the test writes past its triggers.
    run(
        &db,
        "ALTER TABLE staff.token_key DISABLE TRIGGER USER; UPDATE staff.token_key SET listed_at \
         = now() - interval '8 days'; ALTER TABLE staff.token_key ENABLE TRIGGER USER",
    );

    let name = format!("wallet-testdb-{}", std::process::id());
    let port = Command::new("docker")
        .args(["port", &name, "5432/tcp"])
        .output()
        .unwrap();
    let database = String::from_utf8(port.stdout).unwrap();
    let cell = Cell {
        folder: Path::new(env!("CARGO_TARGET_TMPDIR")).join("real"),
        database: database.lines().next().unwrap().to_owned(),
        name: db.ask("SELECT current_database()"),
        authority: Authority::new(),
    };
    drop(std::fs::remove_dir_all(&cell.folder));
    let watch_at = free_port();
    let watch_key = format!("watch-1 {}\n", hex(&watch.public())).into_bytes();
    let public = format!("staff {}\n", hex(&lists.public()));
    let secret = "07".repeat(32);
    let staff_part = Part::home(Module::Staff).unwrap();
    let access = cell.start(
        Path::new(env!("CARGO_BIN_EXE_staff-access")),
        staff_part,
        &[
            ("module", secret.clone().into_bytes()),
            ("list-key", lists.document.clone()),
            ("lists", public.clone().into_bytes()),
            ("site", administration.files[0].1.clone()),
            ("custodians", administration.files[1].1.clone()),
            ("staff-keys", administration.files[2].1.clone()),
            ("settings-unchanged", Vec::new()),
            ("token-staff-1", tokens.document.clone()),
            ("watch", watch_key.clone()),
        ],
        &format!("watch.address = {watch_at}\n"),
    );
    built(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../.."),
        None,
        "staff-part",
    );
    let configuration_part = Part::Own("staff", Module::Configuration);
    let pack = cell.folder.join("pack.json");
    std::fs::write(&pack, release::PACK).unwrap();
    std::fs::write(cell.folder.join("pack.json.sig"), release::signed_pack()).unwrap();
    let trust = release::trust();
    let config_program =
        Path::new(env!("CARGO_BIN_EXE_staff-access")).with_file_name("staff-configuration");
    let mut config = cell.start(
        &config_program,
        configuration_part,
        &[
            ("trust", trust.into_bytes()),
            ("lists", public.into_bytes()),
            ("watch", watch_key),
            ("site", administration.files[0].1.clone()),
            ("custodians", administration.files[1].1.clone()),
            ("staff-keys", administration.files[2].1.clone()),
        ],
        &format!(
            "cell.institution = {INSTITUTION}\npack.file = {}\nstaff.address = {}\n\
             watch.address = {watch_at}\n",
            pack.display(),
            access.1
        ),
    );
    let staff = (&access, staff_part);
    let cell = &cell;

    // The first start without any answer of the watch: nobody signs in.
    let first = sign_in(cell, staff, &security_key, &browser).await;
    assert_eq!(first.0, 503, "{first:?}");

    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("watch-build");
    built(
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../../watch"),
        Some(&target),
        "wallet-watch",
    );
    let folder = cell.folder(
        "watch",
        Part::Shared("watch"),
        &[
            ("signing", watch.document.clone()),
            ("signing.kid", b"watch-1".to_vec()),
        ],
    );
    let at = folder.to_str().unwrap();
    let settings = format!(
        "cell.id = {CELL}\ncell.environment = test\nserver.listen = {watch_at}\n\
         database.address = {}\ndatabase.name = {}\ncertificates.folder = {at}/certificates\n\
         keys.folder = {at}/keys\narchive.folder = {at}/archive\n",
        cell.database, cell.name
    );
    let program = target.join("debug/wallet-watch");
    let _watch = Running(Cell::spawn(&program, &folder, &settings), watch_at);

    let from = Timer::now();
    let signed_in = loop {
        let (status, body) = sign_in(cell, staff, &security_key, &browser).await;
        if status == 200 {
            break body;
        }
        assert!(from.elapsed() < Duration::from_secs(5), "{status} {body}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let token = signed_in["token"].as_str().unwrap().to_owned();
    let (token, browser) = (&token, &browser);
    let own = |token: String| async move {
        let pass = pass(&token, browser, "staff.ListSessions");
        let request = ("{}", Some(pass.as_str()));
        cell.call(staff, STAFF_SERVICE, "ListSessions", request)
            .await
            .0
    };
    assert_eq!(within(200, || own(token.clone())).await, 200);
    // Another program takes the pass: without a right the session is there and nothing is open.
    let other = async |running: &Running| {
        let pass = pass(token, browser, "config.ListVersions");
        let request = ("{}", Some(pass.as_str()));
        let to = (running, configuration_part);
        cell.call(to, "wallet.v1.ConfigService", "ListVersions", request)
            .await
            .0
    };
    assert_eq!(within(403, || other(&config)).await, 403);
    // Two access administrators give the right to view the configuration: it is read.
    administration.assign(&db, "wallet.config.view");
    assert_eq!(within(200, || other(&config)).await, 200);
    // After a hard stop of the reading program the right is still known.
    config = cell.restart(config, &config_program, configuration_part);
    assert_eq!(within(200, || other(&config)).await, 200);
    // Taken away, it acts within 5 s (STF-003), also after another hard stop.
    grants::Administration::take_away(&db);
    assert_eq!(within(403, || other(&config)).await, 403);
    config = cell.restart(config, &config_program, configuration_part);
    assert_eq!(within(403, || other(&config)).await, 403);
    // A changed token, and one of another cell, are of nobody.
    let mut changed = token.clone();
    let last = changed.pop().unwrap();
    changed.push(if last == 'A' { 'B' } else { 'A' });
    assert_eq!(own(changed).await, 401);

    // The watch stops the security key by the ID of its credential (watch.md).
    run_watch(&db, &format!("key:{}", url(CREDENTIAL)));
    assert_eq!(within(401, || own(token.clone())).await, 401);
    assert_eq!(within(401, || other(&config)).await, 401);
    let again = sign_in(cell, staff, &security_key, browser).await;
    assert!(
        again.0 != 200 && again.1.get("token").is_none(),
        "{again:?}"
    );
    let confirmed = db.ask("SELECT count(DISTINCT part) FROM watch.confirmation");
    assert_eq!(confirmed, "2");
}

/// A stop order as a person with the right orders it; the watch signs it when it serves it.
fn run_watch(db: &TestDb, scope: &str) {
    db.psql(
        "wallet_watch",
        &[&format!(
            "INSERT INTO watch.stop_order (n, action, scope, reason, by, restriction, statement) \
             VALUES (1, 'stop', '{scope}', 'lost', 'staff:stf_1', 'stop', 'served-signed')"
        )],
    )
    .unwrap();
}
