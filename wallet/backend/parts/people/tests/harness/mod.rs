// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One program as a real process against a real database, and a call to it over TLS.

#[path = "../../../../kit/program/tests/all/authority.rs"]
pub mod authority;

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

pub use authority::{Authority, NOW};
use kit_contract::Module;
use kit_ids::{CellId, SystemClock};
use kit_program::client::{self, Answer, CallFault, Request, Target};
use kit_program::tls::FolderSource;
use kit_request::{Home, Part};
use kit_testdb::TestDb;
use proofs::Env;

pub const CELL: &str = "cel_01m8qedc00e008000000000001";
pub const INSTITUTION: &str = "ins_01m8qedc00e008000000000001";
pub const CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";

pub fn home(part: Part) -> Home {
    Home {
        cell: CellId::parse(CELL).unwrap(),
        env: Env::Test,
        part,
    }
}

/// The server, killed with its test also when the test fails.
pub struct Running(pub Child);

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

pub fn free_port() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

pub fn database_address() -> String {
    let name = format!("wallet-testdb-{}", std::process::id());
    let out = Command::new("docker")
        .args(["port", &name, "5432/tcp"])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    text.lines().next().unwrap().to_owned()
}

pub struct Installation {
    pub consent_health: SocketAddr,
    consent: SocketAddr,
    binary: &'static str,
    pub folder: PathBuf,
    pub listen: SocketAddr,
    health: SocketAddr,
    pub authority: Authority,
    server: Part,
}

impl Installation {
    /// `binary` is the program.
    pub fn new(db: &TestDb, module: Module, binary: &'static str) -> Self {
        let server = Part::home(module).unwrap();
        let own_folder = format!("{}-{}", module.name(), db.ask("SELECT current_database()"));
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(own_folder);
        let authority = Authority::new();
        let own = authority.issue(&[&home(server).identity(server)], NOW);
        authority.folder(&folder.join("certificates"), &own);
        std::fs::create_dir_all(folder.join("keys")).unwrap();
        let key = "07".repeat(32);
        std::fs::write(
            folder.join("keys/module"),
            format!("mark {key}\nseal {key}\n"),
        )
        .unwrap();
        let (listen, health) = (free_port(), free_port());
        let database = database_address();
        let name = db.ask("SELECT current_database()");
        let at = folder.to_str().unwrap();
        std::fs::write(
            folder.join("keys/persons"),
            format!("1 {}\n", "09".repeat(32)),
        )
        .unwrap();
        let (consent, consent_health) = (free_port(), free_port());
        let file = format!(
            "consent.listen = {consent}\nconsent.health = {consent_health}\n\
             cell.id = {CELL}\ncell.environment = test\n\
             server.listen = {listen}\nserver.health = {health}\nserver.shutdownGrace = 5s\n\
             database.address = {database}\ndatabase.name = {name}\ninstitution = {INSTITUTION}\n\
             certificates.folder = {at}/certificates\nkeys.folder = {at}/keys\n",
        );
        std::fs::write(folder.join("people.conf"), file).unwrap();
        Self {
            consent_health,
            consent,
            binary,
            folder,
            listen,
            health,
            authority,
            server,
        }
    }

    pub fn command(&self) -> Command {
        let mut command = Command::new(self.binary);
        command.arg(self.folder.join("people.conf")).env_clear();
        command
    }

    pub fn start(&self) -> Running {
        let log = std::fs::File::create(self.folder.join("log")).unwrap();
        let mut command = self.command();
        command.stdout(Stdio::null()).stderr(Stdio::from(log));
        let mut child = command.spawn().map(Running).unwrap();
        for _ in 0..200 {
            if self.ready() {
                return child;
            }
            if child.0.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let log = std::fs::read_to_string(self.folder.join("log")).unwrap();
        panic!("not ready: {}\n{log}", self.state());
    }

    pub fn ready(&self) -> bool {
        self.state().starts_with("HTTP/1.1 200")
    }

    /// What the program says of its dependencies.
    fn state(&self) -> String {
        let Ok(mut socket) = TcpStream::connect(self.health) else {
            return String::new();
        };
        drop(socket.set_read_timeout(Some(Duration::from_secs(5))));
        let mut answer = String::new();
        drop(socket.write_all(b"GET /readyz HTTP/1.1\r\nhost: a\r\n\r\n"));
        drop(socket.read_to_string(&mut answer));
        answer
    }

    pub async fn ask(
        &self,
        from: Part,
        module: Option<Module>,
        (service, operation): (&'static str, &str),
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<Answer, CallFault> {
        let identity = self
            .authority
            .issue(&[&home(self.server).identity(from)], NOW);
        let folder = self.folder.join(from.name().replace('/', "-"));
        let source = Arc::new(FolderSource::new(self.authority.folder(&folder, &identity)));
        let target = Target {
            part: self.server,
            address: match service {
                "wallet.v1.ConsentService" => self.consent,
                _ => self.listen,
            },
            service,
            boundaries: kit_flow::Boundaries::default(),
        };
        let purpose = module.and_then(|m| m.purposes().first().copied());
        let request = Request {
            operation,
            module,
            purpose: purpose.unwrap_or(""),
            body: body.as_bytes(),
            time: Duration::from_secs(10),
            headers,
        };
        client::call(source, home(from), &target, request, Arc::new(SystemClock)).await
    }
}
