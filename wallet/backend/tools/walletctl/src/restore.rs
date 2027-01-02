// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `cell numbers` and `cell restore` (recovery §4 step 5, §6, `RCV-013`). `numbers` writes what a
//! backup states: the head of the record chain of every schema. `restore` builds the state of a
//! minute from a base backup and the archived log, only into an empty place. The restored server
//! accepts nobody but this tool and the engine, so no part signs in and nothing leaves: the cell
//! is closed. It is proven only if the log reaches the minute, every file is as the backup wrote
//! it, the ledger agrees with its signed roots and no chain is behind what the backup states.

use std::ffi::OsStr;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use kit_db::install;
use kit_ids::{Clock as _, Instant, SystemClock};
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::hex as bytes_of;
use serde_json::{Value, json};

use crate::plan::{Plan, SHARED};
use crate::prove::{Signer, full};
use crate::{Fault, Proven, outside, server};

const STATED: &str = "wallet-cell-numbers-v1";
const WORDS: &str = "wallet-cell-restored-v1";
const RESTORE: [&str; 6] = [
    "restore.base",
    "restore.log",
    "restore.place",
    "restore.minute",
    "restore.programs",
    "restore.statement",
];
/// Names the place as one of this procedure, with the cell and the minute.
const MARKER: &str = "walletctl.restore";
const PROVEN: &str = "walletctl.proven";
/// Before every other rule: nobody but the tool and the engine signs in.
const CLOSED: &str = "local all \"/^(?!(wallet_owner|engine)$)\" reject\n\
    host all \"/^(?!(wallet_owner|engine)$)\" all reject\n";
/// How often, 200 ms apart, the end of the replay of the log is asked for.
const ASKED: u32 = 9_000;

const CHAINS: &str = "SELECT format('%s %s %s %s', n.nspname, x.chain, x.seq, x.h) \
    FROM pg_namespace AS n JOIN pg_class AS c ON c.relnamespace = n.oid \
    AND c.relname = 'kit_chains' AND c.relkind = 'r', \
    LATERAL xmltable('/table/row' PASSING query_to_xml(format('SELECT chain::text AS chain, seq, \
    encode(hash, ''hex'') AS h FROM %I.kit_chains', n.nspname), false, false, '') \
    COLUMNS chain text, seq bigint, h text) AS x ORDER BY 1 LIMIT 100000";

/// What a restore is built from and where it goes.
#[derive(Clone, Debug)]
pub struct From {
    /// The base backup, plain, with its manifest.
    base: PathBuf,
    /// The archived log.
    log: PathBuf,
    /// The empty place of the restored database.
    place: PathBuf,
    /// The minute whose state is wanted.
    minute: Instant,
    /// The folder with `pg_ctl` and `pg_verifybackup`.
    programs: PathBuf,
    /// What the backup states.
    statement: PathBuf,
}

impl Plan {
    /// The file of `cell restore`.
    ///
    /// # Errors
    /// The first setting that is refused.
    pub fn restore(file: &Path) -> Result<(Self, From), Fault> {
        let known: Vec<_> = SHARED.into_iter().chain(RESTORE).collect();
        let settings = Settings::load(file, &known)?;
        let minute = Instant::parse(settings.text("restore.minute")?)
            .map_err(|_| ConfigFault::Invalid("restore.minute", "a moment in UTC"))?;
        let from = From {
            base: settings.path("restore.base")?,
            log: settings.path("restore.log")?,
            place: settings.path("restore.place")?,
            minute,
            programs: settings.path("restore.programs")?,
            statement: settings.path("restore.statement")?,
        };
        // It stands in the command of the server that reads the log.
        let plain = |b: u8| b.is_ascii_alphanumeric() || b"/_.-".contains(&b);
        if !from
            .log
            .to_str()
            .is_some_and(|text| text.bytes().all(plain))
        {
            return Err(ConfigFault::Invalid("restore.log", "a plain path").into());
        }
        Ok((Self::shared(&settings)?, from))
    }
}

async fn chains(plan: &Plan) -> Result<Vec<String>, Fault> {
    let config = server::config(plan, "wallet_owner", &plan.database);
    let found = install::names(config, CHAINS).await;
    found.map_err(|_| Fault::Server("it does not name its chains"))
}

fn signer(plan: &Plan) -> Result<Signer, Fault> {
    Signer::read(&plan.keys.join("prove")).ok_or(Fault::Keys("the key of the proof"))
}

/// What the backup states: the head of every record chain, signed.
///
/// # Errors
/// A key that is missing, or a database that does not answer.
pub async fn numbers(plan: &Plan) -> Result<String, Fault> {
    let signer = signer(plan)?;
    let chains = chains(plan).await?;
    let at = SystemClock.now().to_string();
    let result = json!({ "cellId": plan.cell, "at": at, "chains": chains });
    Ok(signer.line(STATED, &result))
}

/// The time and the chains of a statement of this cell with a good signature; nothing
/// otherwise.
fn stated(plan: &Plan, signer: &Signer, file: &Path) -> Option<(Instant, Vec<String>)> {
    let text = fs::read_to_string(file).ok()?;
    let value = configuration::json::parse(text.trim_end().as_bytes())?;
    let result = value.get("result")?;
    let signature = bytes_of(value.get("signature")?.as_str()?)?;
    let message = format!("{STATED}\n{}", configuration::json::canonical(result));
    UnparsedPublicKey::new(&ED25519, signer.public())
        .verify(message.as_bytes(), &signature)
        .ok()?;
    if result.get("cellId")?.as_str()? != plan.cell {
        return None;
    }
    let at = Instant::parse(result.get("at")?.as_str()?).ok()?;
    let chains = result.get("chains")?.as_array()?;
    let chains = chains.iter().map(|one| one.as_str().map(str::to_owned));
    Some((at, chains.collect::<Option<_>>()?))
}

/// Whether no chain is behind the statement, and none at the same number has another hash.
type Head<'a> = (u64, &'a str);

fn holds(stated: &[String], found: &[String]) -> bool {
    fn split(line: &str) -> Option<([&str; 2], Head<'_>)> {
        let mut words = line.split(' ');
        let name = [words.next()?, words.next()?];
        Some((name, (words.next()?.parse().ok()?, words.next()?)))
    }
    stated.iter().all(|line| {
        let Some((name, (number, hash))) = split(line) else {
            return false;
        };
        found.iter().filter_map(|one| split(one)).any(|(of, head)| {
            of == name && (head.0 > number || (head.0 == number && head.1 == hash))
        })
    })
}

fn place_fault(_: std::io::Error) -> Fault {
    Fault::Restore("the place cannot be written")
}

fn only_owner(path: &Path) -> Result<(), Fault> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(place_fault)
}

fn control(from: &From, words: &[&OsStr]) -> bool {
    let mut all = vec![OsStr::new("-D"), from.place.as_os_str()];
    all.extend_from_slice(words);
    outside::succeeds(&from.programs.join("pg_ctl"), &all)
}

fn running(from: &From) -> bool {
    control(from, &[OsStr::new("status")])
}

fn stop(from: &From) -> Result<(), Fault> {
    let words = ["-w", "-m", "fast", "stop"].map(OsStr::new);
    if running(from) && !control(from, &words) {
        return Err(Fault::Restore("the restored server does not stop"));
    }
    Ok(())
}

/// Whether a server of a cell answers at the address of the plan.
async fn answers(plan: &Plan) -> bool {
    let config = server::config(plan, "wallet_owner", "postgres");
    install::names(config, "SELECT 'here'").await.is_ok()
}

/// Takes the place: an empty one, or one that this same call has taken before. Answers whether
/// it was proven there.
async fn taken(plan: &Plan, from: &From) -> Result<bool, Fault> {
    let own = format!("{} {}\n", plan.cell, from.minute);
    if answers(plan).await && !running(from) {
        return Err(Fault::Restore("another database runs at this address"));
    }
    fs::create_dir_all(&from.place).map_err(place_fault)?;
    let marker = from.place.join(MARKER);
    match fs::read_to_string(&marker) {
        Ok(text) if text == own => Ok(from.place.join(PROVEN).exists()),
        Ok(_) => Err(Fault::Restore("the place holds another restore")),
        Err(_) => {
            let mut entries = fs::read_dir(&from.place).map_err(place_fault)?;
            if entries.next().is_some() {
                return Err(Fault::Restore("the place is not empty"));
            }
            only_owner(&from.place)?;
            fs::write(&marker, own).map_err(place_fault)?;
            Ok(false)
        }
    }
}

fn emptied(place: &Path) -> Result<(), Fault> {
    for entry in fs::read_dir(place).map_err(place_fault)? {
        let entry = entry.map_err(place_fault)?;
        if entry.file_name() == MARKER {
            continue;
        }
        let path = entry.path();
        let folder = entry.file_type().map_err(place_fault)?.is_dir();
        if folder {
            fs::remove_dir_all(path).map_err(place_fault)?;
        } else {
            fs::remove_file(path).map_err(place_fault)?;
        }
    }
    Ok(())
}

/// Copies files and folders; anything else, such as a link, is refused.
fn copied(from: &Path, to: &Path) -> Result<(), Fault> {
    for entry in fs::read_dir(from).map_err(place_fault)? {
        let entry = entry.map_err(place_fault)?;
        let kind = entry.file_type().map_err(place_fault)?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            fs::create_dir(&target).map_err(place_fault)?;
            only_owner(&target)?;
            copied(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target).map_err(place_fault)?;
        } else {
            return Err(Fault::Restore("the backup holds a link"));
        }
    }
    Ok(())
}

/// The closed rules, and what makes the server read the log up to the minute.
fn prepared(from: &From) -> Result<(), Fault> {
    let hba = from.place.join("pg_hba.conf");
    let rules = fs::read_to_string(&hba).map_err(place_fault)?;
    fs::write(&hba, format!("{CLOSED}{rules}")).map_err(place_fault)?;
    let log = from.log.display();
    // The server takes no `T` and `Z` in this setting.
    let minute = from
        .minute
        .to_string()
        .replace('T', " ")
        .replace('Z', "+00");
    let mut settings = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(from.place.join("postgresql.auto.conf"))
        .map_err(place_fault)?;
    write!(
        settings,
        "\narchive_mode = 'off'\narchive_command = ''\nprimary_conninfo = ''\n\
         restore_command = 'cp {log}/%f %p'\nrecovery_target_time = '{minute}'\n\
         recovery_target_inclusive = on\nrecovery_target_action = 'promote'\n"
    )
    .map_err(place_fault)?;
    fs::write(from.place.join("recovery.signal"), "").map_err(place_fault)
}

/// Starts the server and waits until it has read the log up to the minute. A server that ends
/// has not reached it.
async fn started(plan: &Plan, from: &From) -> bool {
    if !running(from) {
        let port = format!("-p {}", plan.address.port());
        let said = from.place.join("walletctl.server.log");
        let words = [
            OsStr::new("-l"),
            said.as_os_str(),
            OsStr::new("-o"),
            OsStr::new(&port),
            OsStr::new("-w"),
            OsStr::new("-t"),
            OsStr::new("1800"),
            OsStr::new("start"),
        ];
        if !control(from, &words) {
            return false;
        }
    }
    let ended = "SELECT (NOT pg_is_in_recovery())::text";
    for _ in 0..ASKED {
        let config = server::config(plan, "wallet_owner", "postgres");
        let answer = install::names(config, ended).await;
        if answer.is_ok_and(|rows| rows.first().is_some_and(|row| row == "true")) {
            return true;
        }
        if !running(from) {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    false
}

/// The first thing that does not hold, if any.
async fn unproven(
    plan: &Plan,
    from: &From,
    signer: &Signer,
    done: bool,
) -> Result<Option<&'static str>, Fault> {
    let Some((at, stated)) = stated(plan, signer, &from.statement) else {
        return Ok(Some("the statement of the backup is missing or changed"));
    };
    // The server would silently give the end of the backup for an earlier minute.
    if from.minute < at {
        return Ok(Some("the minute is before the backup was done"));
    }
    if !done {
        stop(from)?;
        emptied(&from.place)?;
        let verify = [from.base.as_os_str()];
        if !outside::succeeds(&from.programs.join("pg_verifybackup"), &verify) {
            return Ok(Some("a file of the base backup is missing or changed"));
        }
        copied(&from.base, &from.place)?;
        prepared(from)?;
    }
    if !started(plan, from).await {
        return Ok(Some("the archived log does not reach the minute"));
    }
    match chains(plan).await {
        Ok(found) if holds(&stated, &found) => {}
        _ => {
            return Ok(Some(
                "a chain is behind or differs from what the backup states",
            ));
        }
    }
    match full(plan, None).await {
        Ok((proof, _)) if proof.result == ledger::LedgerProofResult::Succeeded => Ok(None),
        _ => Ok(Some("the ledger does not agree with its roots")),
    }
}

/// Restores the state of the minute and proves it. A repeat after a stop starts again in the
/// same place; after a proof it only checks again.
///
/// # Errors
/// A place that is not free, and a step that could not be carried out. What was carried out and
/// does not hold is no error: the result says so, and the server stays stopped.
pub async fn restore(plan: &Plan, from: &From) -> Result<Proven, Fault> {
    let signer = signer(plan)?;
    let done = taken(plan, from).await?;
    let reason = unproven(plan, from, &signer, done).await?;
    if reason.is_some() {
        stop(from)?;
    } else {
        fs::write(from.place.join(PROVEN), "").map_err(place_fault)?;
    }
    let mut result = json!({
        "cellId": plan.cell,
        "minute": from.minute.to_string(),
        "result": if reason.is_none() { "proven" } else { "notProven" },
        "cell": "closed",
    });
    if let (Some(reason), Some(object)) = (reason, result.as_object_mut()) {
        object.insert("reason".to_owned(), Value::from(reason));
    }
    Ok(Proven {
        succeeded: reason.is_none(),
        signed: signer.line(WORDS, &result),
    })
}
