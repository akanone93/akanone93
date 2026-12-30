// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `cell-sim up <folder>`: a whole simulated cell on this machine. It starts a database server,
//! creates the cell with `walletctl`, starts the programs, makes a first payment and serves until
//! the input ends. `cell-sim once <folder>` ends after the payment.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::time::Duration;

use cell_sim::release::Refused;
use cell_sim::{Database, Programs, create, pay};

const IMAGE: &str = "postgres:18-alpine";
/// How often a running cell gets new certificates.
const RENEWED: Duration = Duration::from_mins(20);
/// The container and the database of the cell.
const NAME: &str = "wallet-cell-sim";
const DATABASE: &str = "cell";

#[expect(
    clippy::disallowed_types,
    reason = "a tool of the developer starts programs of his machine"
)]
fn docker(words: &[&str]) -> Result<String, Refused> {
    let done = std::process::Command::new("docker")
        .args(words)
        .stdin(Stdio::null())
        .output()?;
    if done.status.success() {
        Ok(String::from_utf8(done.stdout)?.trim().to_owned())
    } else {
        Err(String::from_utf8(done.stderr)?.into())
    }
}

/// A database server that nobody outside this machine reaches; it goes with its owner.
struct Server(String);

impl Server {
    fn start() -> Result<Self, Refused> {
        let place = [
            "-p",
            "127.0.0.1::5432",
            "-e",
            "POSTGRES_HOST_AUTH_METHOD=trust",
        ];
        let begin = ["run", "-d", "--rm", "--name", NAME];
        docker(&[&begin[..], &place[..], &[IMAGE][..]].concat())?;
        let mut server = Self(String::new());
        let address = docker(&["port", NAME, "5432/tcp"])?;
        // While it prepares itself the server answers only inside its container.
        let ask = [
            "exec",
            NAME,
            "pg_isready",
            "-q",
            "-h",
            "127.0.0.1",
            "-U",
            "postgres",
        ];
        for _ in 0..300 {
            if docker(&ask).is_ok() {
                address
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .clone_into(&mut server.0);
                return Ok(server);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err("the database server does not answer".into())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(docker(&["rm", "-f", "-v", NAME]));
    }
}

async fn up(folder: &Path, stay: bool) -> Result<(), Refused> {
    std::fs::create_dir_all(folder)?;
    let folder = folder.canonicalize()?;
    let binaries = std::env::current_exe()?;
    let binaries = binaries.parent().ok_or("no folder of programs")?.to_owned();
    let mut out = std::io::stdout();
    let server = Server::start()?;
    let database = Database {
        address: &server.0,
        name: DATABASE,
    };
    writeln!(out, "database: {}", database.address)?;
    out.write_all(create(&folder, &binaries, database).await?.as_bytes())?;
    let programs = Programs::start(&folder, &binaries, database)?;
    for (name, ready) in programs.states() {
        writeln!(out, "{name}: {}", if ready { "ready" } else { "not ready" })?;
    }
    let paid = pay(&folder, &programs).await?;
    writeln!(
        out,
        "payment {}: the payer has {}, the receiver {}",
        paid.movement, paid.payer, paid.receiver
    )?;
    if stay {
        writeln!(out, "the cell runs; end the input to stop it")?;
        out.flush()?;
        let ended = tokio::task::spawn_blocking(|| {
            std::io::copy(&mut std::io::stdin(), &mut std::io::sink()).map(drop)
        });
        let mut ended = std::pin::pin!(ended);
        loop {
            tokio::select! {
                done = ended.as_mut() => return Ok(done??),
                () = tokio::time::sleep(RENEWED) => programs.renew()?,
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let words: Vec<_> = std::env::args_os().skip(1).collect();
    let stay = match words.first().and_then(|word| word.to_str()) {
        Some("up") => true,
        Some("once") => false,
        _ => {
            drop(writeln!(
                std::io::stderr(),
                "use: cell-sim up|once <folder>"
            ));
            return ExitCode::FAILURE;
        }
    };
    let Some(folder) = words.get(1).map(PathBuf::from) else {
        drop(writeln!(
            std::io::stderr(),
            "use: cell-sim up|once <folder>"
        ));
        return ExitCode::FAILURE;
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build();
    let done = runtime
        .map_err(Refused::from)
        .and_then(|runtime| runtime.block_on(Box::pin(up(&folder, stay))));
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(fault) => {
            drop(writeln!(std::io::stderr(), "{fault}"));
            ExitCode::FAILURE
        }
    }
}
