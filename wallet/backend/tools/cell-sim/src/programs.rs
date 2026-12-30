// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The programs of a cell on one machine: each with its own folder of keys and certificates and
//! its own file of settings, exactly as an installation starts them.

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::Duration;

use kit_contract::Module;
use kit_request::Part;

use crate::certificates::{Authority, home};
use crate::release::{CELL, CURRENCY, INSTITUTION, Refused};

/// A program, ended with its owner.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

/// The running programs of the cell.
pub struct Programs {
    running: Vec<(&'static str, Running, SocketAddr)>,
    pub(crate) configuration: SocketAddr,
    pub(crate) people: SocketAddr,
    pub(crate) risk: SocketAddr,
    /// The certificates with which the first payment asks as the engine does.
    pub(crate) caller: PathBuf,
    authority: Authority,
    address: SocketAddr,
    name: String,
}

/// The place of the database.
#[derive(Clone, Copy)]
pub struct Database<'a> {
    /// Where its server listens.
    pub address: &'a str,
    /// Its name.
    pub name: &'a str,
}

fn free() -> Result<SocketAddr, Refused> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?)
}

/// Whether a program says that it is ready.
fn ready(health: SocketAddr) -> bool {
    let Ok(mut socket) = TcpStream::connect(health) else {
        return false;
    };
    let mut answer = String::new();
    let done = socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .and_then(|()| socket.write_all(b"GET /readyz HTTP/1.1\r\nhost: a\r\n\r\n"))
        .and_then(|()| socket.read_to_string(&mut answer));
    done.is_ok() && answer.starts_with("HTTP/1.1 200")
}

struct Start<'a> {
    folder: &'a Path,
    binaries: &'a Path,
    database: Database<'a>,
    authority: Authority,
}

impl Start<'_> {
    #[expect(
        clippy::disallowed_types,
        reason = "a tool of the developer starts programs of his machine"
    )]
    fn program(
        &self,
        (name, binary, part): (&'static str, &str, Part),
        listen: SocketAddr,
        more: &str,
    ) -> Result<(&'static str, Running, SocketAddr), Refused> {
        let health = free()?;
        let certificates = self.authority.issue(home(part)?, name)?;
        let file = format!(
            "cell.id = {CELL}\ninstitution = {INSTITUTION}\ncell.environment = test\nserver.listen = {listen}\n\
             server.health = {health}\nserver.shutdownGrace = 5s\n\
             database.address = {}\ndatabase.name = {}\ncertificates.folder = {}\n\
             keys.folder = {}/keys/{name}\n{more}",
            self.database.address,
            self.database.name,
            certificates.display(),
            self.folder.display(),
        );
        let settings = self.folder.join(format!("{name}.conf"));
        std::fs::write(&settings, file)?;
        let log = self.folder.join(format!("{name}.log"));
        let mut child = std::process::Command::new(self.binaries.join(binary))
            .arg(&settings)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(std::fs::File::create(&log)?))
            .spawn()
            .map(Running)
            .map_err(|_| format!("the program {binary} is not built"))?;
        for _ in 0..600 {
            if ready(health) {
                return Ok((name, child, health));
            }
            if child.0.try_wait()?.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let said = std::fs::read_to_string(&log)?;
        Err(format!("{name} is not ready: {said}").into())
    }
}

impl Programs {
    /// Starts the programs over a cell that `walletctl` has created in this folder.
    ///
    /// # Errors
    /// The first program that is not ready, with what it said.
    pub fn start(folder: &Path, binaries: &Path, database: Database<'_>) -> Result<Self, Refused> {
        let part = |module| Part::home(module).ok_or("a module without a part");
        let start = Start {
            folder,
            binaries,
            database,
            authority: Authority::new(folder.join("certificates"))?,
        };
        let (configuration, people, risk, engine) = (free()?, free()?, free()?, free()?);
        let release = folder.join("release");
        let release = release.display();
        // The engine reads the masked view of a person for these three operations.
        let lines = ["Quote", "Submit", "DecideApproval"]
            .map(|name| format!("party.GetMasked movement movement.{name} 100000 party\n"));
        let purposes = format!("instances 1\n{}", lines.concat());
        for name in ["people", "engine"] {
            std::fs::write(folder.join(format!("keys/{name}/purposes")), &purposes)?;
        }
        let base = format!(
            "cell.institution = {INSTITUTION}\npack.file = {release}/pack.json\n\
             pack.base = {release}/base.json\n"
        );
        let of_staff = Part::Own("staff", Module::Configuration);
        let staff = ("staff", "staff-configuration", of_staff);
        let of_people = ("people", "people", part(Module::Parties)?);
        let of_risk = ("risk", "risk-program", part(Module::Risk)?);
        let of_engine = ("engine", "wallet-engine", part(Module::Movement)?);
        let consent = format!(
            "consent.listen = {}\nconsent.health = {}\n",
            free()?,
            free()?
        );
        let country = format!("risk.currency = {CURRENCY}\nrisk.homeCountry = XV\n");
        let asked = format!(
            "{base}engine.currency = {CURRENCY}\nrisk.address = {risk}\n\
             configuration.address = {configuration}\npeople.address = {people}\n"
        );
        let running = vec![
            start.program(staff, configuration, &base)?,
            start.program(of_people, people, &consent)?,
            start.program(of_risk, risk, &country)?,
            start.program(of_engine, engine, &asked)?,
        ];
        let caller = start
            .authority
            .issue(home(part(Module::Movement)?)?, "caller")?;
        Ok(Self {
            running,
            configuration,
            people,
            risk,
            caller,
            authority: start.authority,
            address: database.address.parse()?,
            name: database.name.to_owned(),
        })
    }

    /// New certificates for every program; the old ones count for less than an hour.
    ///
    /// # Errors
    /// What `openssl` refuses.
    pub fn renew(&self) -> Result<(), Refused> {
        let part = |module| Part::home(module).ok_or("a module without a part");
        for (name, of) in [
            ("staff", Part::Own("staff", Module::Configuration)),
            ("people", part(Module::Parties)?),
            ("risk", part(Module::Risk)?),
            ("engine", part(Module::Movement)?),
            ("caller", part(Module::Movement)?),
        ] {
            self.authority.issue(home(of)?, name)?;
        }
        Ok(())
    }

    /// The database of the cell for one role.
    pub(crate) fn database(&self, user: &str) -> Result<kit_db::Database, Refused> {
        let mut config = kit_db::Config::new();
        config
            .host(self.address.ip().to_string())
            .port(self.address.port())
            .user(user)
            .dbname(&self.name);
        let program = kit_db::Program {
            instance: "cell-sim".to_owned(),
            build: kit_db::Digest::new([0; 32]),
        };
        let limits = kit_db::Limits {
            connections: 4,
            statement: Duration::from_secs(5),
            lock_wait: Duration::from_secs(2),
        };
        Ok(kit_db::Database::open(
            config,
            kit_db::NoTls,
            program,
            limits,
        )?)
    }

    /// The name of each program and whether it is ready now.
    #[must_use]
    pub fn states(&self) -> Vec<(&'static str, bool)> {
        let all = self.running.iter();
        all.map(|(name, _, health)| (*name, ready(*health)))
            .collect()
    }
}
