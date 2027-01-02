// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `part replace` and `part rollback` on one machine without an orchestrator (recovery §6,
//! `RCV-013`). Only a build that the signed list of the release line names is started; a
//! rollback takes an earlier one. The new program counts once it says on `/readyz` that it is
//! ready, within at most five minutes; otherwise the program of before stands again.

use std::ffi::OsStr;
use std::fs;
use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::hex as bytes_of;

use crate::keys::hex;
use crate::{Fault, outside};

const PART: [&str; 8] = [
    "part.name",
    "part.program",
    "part.config",
    "part.builds",
    "part.digest",
    "part.health",
    "part.wait",
    "release.key",
];
/// What the release line signs before the list of approved builds.
const WORDS: &str = "wallet-approved-builds-v1\n";
/// The longest wait for a program to be ready, in seconds (recovery §6).
const LONGEST: u64 = 300;
/// What one machine cannot do by itself.
const PLAN: &str = "plan for the orchestrator, not carried out here:\n\
    1. replace one instance after the other; guard, PIN service, gates and watch not within 30 days\n\
    2. give each new instance its certificate after it has proven its build\n\
    3. end the identities of the old instances and copy their memory to the archive first\n";

/// One call.
#[derive(Clone, Debug)]
pub struct Change {
    name: String,
    program: PathBuf,
    config: PathBuf,
    builds: PathBuf,
    digest: String,
    health: SocketAddr,
    wait: u64,
    release_line: Vec<u8>,
}

impl Change {
    /// The file of `part replace` and `part rollback`.
    ///
    /// # Errors
    /// The first setting that is refused.
    pub fn read(file: &Path) -> Result<Self, Fault> {
        let settings = Settings::load(file, &PART)?;
        let key = bytes_of(settings.text("release.key")?).filter(|key| key.len() == 32);
        let digest = settings.text("part.digest")?.to_owned();
        if bytes_of(&digest).is_none_or(|bytes| bytes.len() != 32) {
            return Err(ConfigFault::Invalid("part.digest", "a SHA-256 in hex").into());
        }
        let wait = settings.text("part.wait")?.parse().ok();
        let wait = wait.filter(|seconds| (1..=LONGEST).contains(seconds));
        Ok(Self {
            name: settings.text("part.name")?.to_owned(),
            program: settings.path("part.program")?,
            config: settings.path("part.config")?,
            builds: settings.path("part.builds")?,
            digest,
            health: settings.local_address("part.health")?,
            wait: wait.ok_or(ConfigFault::Invalid("part.wait", "1 to 300 seconds"))?,
            release_line: key.ok_or(ConfigFault::Invalid("release.key", "a public key"))?,
        })
    }

    fn beside(&self, ending: &str) -> PathBuf {
        let mut name = self.program.clone().into_os_string();
        name.push(ending);
        PathBuf::from(name)
    }

    /// The signed list: its own number, and the approved builds of this part with theirs.
    fn approved(&self) -> Option<(u64, Vec<(u64, String)>)> {
        let list = fs::read_to_string(self.builds.join("approved")).ok()?;
        let signature = fs::read_to_string(self.builds.join("approved.sig")).ok()?;
        let signature = bytes_of(signature.trim_end())?;
        UnparsedPublicKey::new(&ED25519, &self.release_line)
            .verify(format!("{WORDS}{list}").as_bytes(), &signature)
            .ok()?;
        let mut lines = list.lines();
        let own = lines.next()?.strip_prefix("list ")?.parse().ok()?;
        let mut found = Vec::new();
        for line in lines {
            let mut words = line.split(' ');
            let (part, number, digest) = (words.next()?, words.next()?, words.next()?);
            if part == self.name {
                found.push((number.parse().ok()?, digest.to_owned()));
            }
        }
        Some((own, found))
    }

    /// Keeps the number of the list beside the program; a list with a lower one than was ever
    /// accepted could bring a withdrawn build back.
    fn newest(&self, number: u64) -> Result<(), Fault> {
        let file = self.beside(".list");
        let kept = match fs::read_to_string(&file) {
            Ok(text) => text.trim_end().parse().ok(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(0),
            Err(_) => None,
        };
        let kept: u64 = kept.ok_or(Fault::Part("the number of the last list cannot be read"))?;
        if number < kept {
            return Err(Fault::Part("the list is older than one already accepted"));
        }
        let new = self.beside(".list.new");
        fs::write(&new, format!("{number}\n")).map_err(fault)?;
        fs::rename(new, file).map_err(fault)
    }
}

fn digest_of(file: &Path) -> Option<String> {
    let content = fs::read(file).ok()?;
    Some(hex(digest(&SHA256, &content).as_ref()))
}

fn fault(_: std::io::Error) -> Fault {
    Fault::Part("a file of the program cannot be written")
}

/// Puts the content of `from` in the place of the program, whole or not at all.
fn put(change: &Change, from: &Path, expected: &str) -> Result<(), Fault> {
    use std::os::unix::fs::PermissionsExt as _;
    let new = change.beside(".new");
    fs::copy(from, &new).map_err(fault)?;
    if digest_of(&new).as_deref() != Some(expected) {
        return Err(Fault::Part("the build is not the one of the list"));
    }
    fs::set_permissions(&new, fs::Permissions::from_mode(0o755)).map_err(fault)?;
    fs::rename(new, &change.program).map_err(fault)
}

/// The state and the start time of a process, which together with its number name it.
fn process(id: u32) -> Option<(char, u64)> {
    let text = fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
    let mut words = text.rsplit_once(')')?.1.split_whitespace();
    let state = words.next()?.chars().next()?;
    Some((state, words.nth(18)?.parse().ok()?))
}

/// The instance that this tool has started and that still runs, with the digest of its build.
fn instance(change: &Change) -> Option<(u32, String)> {
    let text = fs::read_to_string(change.beside(".running")).ok()?;
    let mut words = text.split_whitespace();
    let id = words.next()?.parse().ok()?;
    let start: u64 = words.next()?.parse().ok()?;
    let digest = words.next()?.to_owned();
    let (state, since) = process(id)?;
    (since == start && state != 'Z').then_some((id, digest))
}

/// Ends the instance, and waits until its address is silent: a process can be gone a moment
/// before its socket is.
async fn stop(change: &Change) -> Result<(), Fault> {
    if instance(change).is_none() {
        return Ok(());
    }
    for signal in ["-TERM", "-KILL"] {
        if let Some((id, _)) = instance(change) {
            let id = id.to_string();
            let words = [OsStr::new(signal), OsStr::new(&id)];
            outside::succeeds(Path::new("/bin/kill"), &words);
        }
        for _ in 0..100 {
            if instance(change).is_none() && asked(change.health).is_none() {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    Err(Fault::Part("the running program does not end"))
}

/// Whether something on the health address answers at all, and whether it says it is ready.
fn asked(address: SocketAddr) -> Option<bool> {
    let second = Duration::from_secs(1);
    let mut stream = TcpStream::connect_timeout(&address, second).ok()?;
    stream.set_read_timeout(Some(second)).ok()?;
    let request = b"GET /readyz HTTP/1.0\r\nHost: localhost\r\n\r\n";
    let mut first = [0; 12];
    let answered = stream.write_all(request).is_ok() && stream.read_exact(&mut first).is_ok();
    Some(answered && first.ends_with(b" 200") && first.starts_with(b"HTTP/1."))
}

/// Starts the installed program and waits until it says that it is ready. Somebody else who
/// answers at its address would say so in its place: then nothing is started.
async fn start(change: &Change, build: &str) -> Result<bool, Fault> {
    if asked(change.health).is_some() {
        return Err(Fault::Part(
            "a program that this tool has not started answers",
        ));
    }
    let words = [change.config.as_os_str()];
    let Ok(child) = outside::command(&change.program, &words).spawn() else {
        return Ok(false);
    };
    let id = child.id();
    let Some((_, since)) = process(id) else {
        return Ok(false);
    };
    let line = format!("{id} {since} {build}\n");
    fs::write(change.beside(".running"), line).map_err(fault)?;
    for _ in 0..change.wait.saturating_mul(5) {
        if instance(change).is_none() {
            return Ok(false);
        }
        if asked(change.health) == Some(true) {
            return Ok(instance(change).is_some());
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    Ok(false)
}

/// Replaces the program of a part by the build of the file, or goes back to an earlier one. A
/// repeat finds what was done and goes on.
///
/// # Errors
/// A build that is not approved, and a step that could not be carried out. A build that is not
/// ready in time is no error: the program of before stands again, and the text says so.
pub async fn change(change: &Change, back: bool) -> Result<String, Fault> {
    let refused = Fault::Part("the list of approved builds is missing or not signed");
    let (list, approved) = change.approved().ok_or(refused)?;
    change.newest(list)?;
    let number = |wanted: &str| approved.iter().find(|(_, d)| d == wanted).map(|(n, _)| *n);
    let target = number(&change.digest);
    let target = target.ok_or(Fault::Part("the build is not approved"))?;
    let current = digest_of(&change.program);
    let installed = current.as_deref() == Some(change.digest.as_str());
    if back
        && !installed
        && current
            .as_deref()
            .and_then(number)
            .is_none_or(|now| now <= target)
    {
        return Err(Fault::Part("a rollback takes an earlier approved build"));
    }
    // A build that the list no longer names has no number to compare with: away from it leads
    // only the newest one, so that a withdrawal opens no way back without a rollback.
    let least = current.as_deref().and_then(|now| {
        let newest = approved.iter().map(|(number, _)| *number).max();
        number(now).or(newest)
    });
    if !back && least.is_some_and(|least| target < least) {
        return Err(Fault::Part("only a rollback goes back to an earlier build"));
    }
    let word = if back { "rollback" } else { "replace" };
    if !installed {
        if current.is_some() {
            fs::copy(&change.program, change.beside(".former")).map_err(fault)?;
        }
        put(change, &change.builds.join(&change.digest), &change.digest)?;
    }
    let runs = instance(change).is_some_and(|(_, build)| build == change.digest);
    if runs && asked(change.health) == Some(true) {
        return Ok(format!("part {word}: proven, ready\n{PLAN}"));
    }
    stop(change).await?;
    if start(change, &change.digest).await? {
        return Ok(format!("part {word}: proven, ready\n{PLAN}"));
    }
    stop(change).await?;
    let former = change.beside(".former");
    let before = digest_of(&former).filter(|d| *d != change.digest && number(d).is_some());
    let stands = match before {
        Some(before) => {
            put(change, &former, &before)?;
            if start(change, &before).await? {
                "the build of before is ready again"
            } else {
                "the build of before stands but is not ready"
            }
        }
        None => "there is no approved build of before",
    };
    Err(Fault::Differences(format!(
        "part {word}: not proven, not ready in time; {stands}\n"
    )))
}
