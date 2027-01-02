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

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use kit_db::install;
use kit_ids::{Clock as _, Instant, SystemClock};
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::hex as bytes_of;
use serde_json::{Value, json};

use crate::keys::hex;
use crate::plan::{Plan, SHARED};
use crate::prove::{Signer, full};
use crate::{Fault, Proven, outside, server};

const STATED: &str = "wallet-cell-numbers-v1";
const WORDS: &str = "wallet-cell-restored-v1";
const NUMBERS: &str = "numbers.manifest";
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
/// Before every other rule: nobody but the tool and the engine signs in, and nobody copies the
/// log: `all` databases do not take in `replication`.
const CLOSED: &str = "local all \"/^(?!(wallet_owner|engine)$)\" reject\n\
    host all \"/^(?!(wallet_owner|engine)$)\" all reject\n\
    local replication all reject\n\
    host replication all all reject\n";
/// The settings of the backup that the server reads; `pg_verifybackup` does not look at them.
const SETTINGS: &str = "postgresql.auto.conf";
/// The most chains that a statement holds; at this number the question was cut off.
const MOST: usize = 100_000;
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
    /// The file of `cell numbers`: the database, and the manifest of the backup just taken.
    ///
    /// # Errors
    /// The first setting that is refused.
    pub fn numbers(file: &Path) -> Result<(Self, PathBuf), Fault> {
        let known: Vec<_> = SHARED.into_iter().chain([NUMBERS]).collect();
        let settings = Settings::load(file, &known)?;
        Ok((Self::shared(&settings)?, settings.path(NUMBERS)?))
    }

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
        // Both stand in settings of the server.
        let plain = |b: u8| b.is_ascii_alphanumeric() || b"/_.-".contains(&b);
        let named = [("restore.log", &from.log), ("restore.place", &from.place)];
        for (name, path) in named {
            if !path.to_str().is_some_and(|text| text.bytes().all(plain)) {
                return Err(ConfigFault::Invalid(name, "a plain path").into());
            }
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

/// The SHA-256 of a file; of a file that is not there, a word that no file has.
fn sum(file: &Path) -> Option<String> {
    match fs::read(file) {
        Ok(content) => Some(hex(digest(&SHA256, &content).as_ref())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some("none".to_owned()),
        Err(_) => None,
    }
}

/// What the backup states: its manifest and settings, and the head of every record chain,
/// signed.
///
/// # Errors
/// A key or a manifest that is missing, a database that does not answer, and one whose chains
/// are none or too many.
pub async fn numbers(plan: &Plan, manifest: &Path) -> Result<String, Fault> {
    let signer = signer(plan)?;
    let chains = chains(plan).await?;
    if chains.is_empty() || chains.len() >= MOST {
        return Err(Fault::Server("its chains are none or too many to state"));
    }
    let missing = Fault::Restore("the manifest of the backup cannot be read");
    let named = manifest.is_file().then(|| sum(manifest)).flatten();
    let named = named.ok_or(missing)?;
    let settings = sum(&manifest.with_file_name(SETTINGS));
    let settings = settings.ok_or(Fault::Restore("the settings of the backup cannot be read"))?;
    let at = SystemClock.now().to_string();
    let result = json!({
        "cellId": plan.cell,
        "at": at,
        "manifest": named,
        "settings": settings,
        "chains": chains,
    });
    Ok(signer.line(STATED, &result))
}

/// What a statement of this cell with a good signature says.
struct Stated {
    at: Instant,
    manifest: String,
    settings: String,
    chains: Vec<String>,
}

fn stated(plan: &Plan, signer: &Signer, file: &Path) -> Option<Stated> {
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
    let word = |name| result.get(name)?.as_str().map(str::to_owned);
    let chains = result.get("chains")?.as_array()?.iter();
    let chains = chains.map(|one| one.as_str().map(str::to_owned));
    let chains: Vec<String> = chains.collect::<Option<_>>()?;
    (!chains.is_empty()).then_some(Stated {
        at: Instant::parse(&word("at")?).ok()?,
        manifest: word("manifest")?,
        settings: word("settings")?,
        chains,
    })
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

/// Whether the server of the place reads the rules of the place, and they close it. A server
/// with a rule that it cannot read does not start, so that the file is what is in force.
fn closed(from: &From) -> bool {
    let hba = from.place.join("pg_hba.conf");
    let words = [
        OsStr::new("-C"),
        OsStr::new("hba_file"),
        OsStr::new("-D"),
        from.place.as_os_str(),
    ];
    let read = outside::output(&from.programs.join("postgres"), &words);
    read.is_some_and(|read| Path::new(read.trim_end()) == hba)
        && fs::read_to_string(&hba).is_ok_and(|rules| rules.starts_with(CLOSED))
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
        Ok(text) if text == own => {
            let proven = from.place.join(PROVEN).exists();
            // Somebody has opened the cell: it is in use, and nothing here touches it.
            if proven && !closed(from) {
                return Err(Fault::Restore("the cell of the place was opened"));
            }
            Ok(proven)
        }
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
    let place = from.place.display();
    let mut settings = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(from.place.join(SETTINGS))
        .map_err(place_fault)?;
    write!(
        settings,
        "\nhba_file = '{place}/pg_hba.conf'\nident_file = '{place}/pg_ident.conf'\n\
         archive_mode = 'off'\narchive_command = ''\nprimary_conninfo = ''\n\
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

/// Copies the backup into the place, checks that copy, which is what runs, and prepares it.
fn built(from: &From, stated: &Stated) -> Result<Option<&'static str>, Fault> {
    stop(from)?;
    emptied(&from.place)?;
    copied(&from.base, &from.place)?;
    let ignored = format!("--ignore={MARKER}");
    let words = [OsStr::new(&ignored), from.place.as_os_str()];
    if !outside::succeeds(&from.programs.join("pg_verifybackup"), &words) {
        return Ok(Some("a file of the base backup is missing or changed"));
    }
    let manifest = sum(&from.place.join("backup_manifest"));
    let settings = sum(&from.place.join(SETTINGS));
    if manifest.as_ref() != Some(&stated.manifest)
        || settings.as_ref() != Some(&stated.settings)
        || from.place.join("standby.signal").exists()
    {
        return Ok(Some("the backup is not the one of the statement"));
    }
    prepared(from)?;
    Ok(None)
}

/// The first thing that does not hold, if any.
async fn unproven(
    plan: &Plan,
    from: &From,
    signer: &Signer,
    done: bool,
) -> Result<Option<&'static str>, Fault> {
    let Some(stated) = stated(plan, signer, &from.statement) else {
        return Ok(Some("the statement of the backup is missing or changed"));
    };
    // The server would silently give the end of the backup for an earlier minute.
    if from.minute < stated.at {
        return Ok(Some("the minute is before the backup was done"));
    }
    if !done && let Some(reason) = built(from, &stated)? {
        return Ok(Some(reason));
    }
    if !started(plan, from).await {
        return Ok(Some("the archived log does not reach the minute"));
    }
    if !closed(from) {
        return Ok(Some("the rules of the place do not close the server"));
    }
    match chains(plan).await {
        Ok(found) if found.len() < MOST && holds(&stated.chains, &found) => {}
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
