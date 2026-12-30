// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! For the tests of the programs: an authority made with `openssl`, certificates of parts,
//! settings files, and a program that is started, stopped hard and asked.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    unreachable_pub,
    dead_code,
    reason = "a failed step stops the test; each test program uses a part of the helpers"
)]

use std::io::Write as _;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use wallet_door::{Files, post};

static NEXT: AtomicU32 = AtomicU32::new(0);

fn run(command: &mut Command) {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

pub fn now_seconds() -> i64 {
    let passed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    passed.as_secs().try_into().unwrap()
}

pub fn private(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// A free port of this machine.
pub fn free() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap()
}

/// The authority of one test, in a folder of its own.
pub struct Pki {
    pub folder: PathBuf,
}

const EC: [&str; 5] = [
    "-newkey",
    "ec",
    "-pkeyopt",
    "ec_paramgen_curve:P-256",
    "-nodes",
];

impl Pki {
    pub fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let name = format!("wallet-door-{}-{n}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        run(Command::new("openssl")
            .current_dir(&folder)
            .args(["req", "-x509"])
            .args(EC)
            .args(["-keyout", "ca.key", "-out", "authority.pem"])
            .args(["-days", "1", "-subj", "/CN=authority"]));
        let config = "[ca]\ndefault_ca=d\n[d]\ndatabase=index\nnew_certs_dir=.\nserial=serial\n\
                      default_md=sha256\npolicy=p\nunique_subject=no\n\
                      [p]\ncommonName=supplied\n";
        std::fs::write(folder.join("ca.cnf"), config).unwrap();
        std::fs::write(folder.join("index"), "").unwrap();
        std::fs::write(folder.join("serial"), "01\n").unwrap();
        Self { folder }
    }

    /// A folder with the certificate of this name, valid from `from` to `until`, seconds from
    /// now.
    pub fn issue(&self, name: &str, from: i64, until: i64) -> PathBuf {
        let now = now_seconds();
        self.issue_names(&format!("URI:{name}"), now + from, now + until)
    }

    /// The same with these subject names, valid from and until these seconds since 1970.
    pub fn issue_names(&self, names: &str, from: i64, until: i64) -> PathBuf {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let own = self.folder.join(format!("id{n}"));
        std::fs::create_dir_all(&own).unwrap();
        let date = |seconds: i64| {
            let at = format!("@{seconds}");
            let output = Command::new("date")
                .args(["-u", "-d", &at, "+%Y%m%d%H%M%SZ"])
                .output()
                .unwrap();
            String::from_utf8(output.stdout).unwrap().trim().to_owned()
        };
        let extensions = format!(
            "subjectAltName={names}\nextendedKeyUsage=serverAuth,clientAuth\n\
             basicConstraints=CA:FALSE\n"
        );
        std::fs::write(own.join("ext"), extensions).unwrap();
        let path = |file: &str| own.join(file).display().to_string();
        run(Command::new("openssl")
            .arg("req")
            .arg("-new")
            .args(EC)
            .args(["-keyout", &path("key"), "-out", &path("csr")])
            .args(["-subj", "/CN=part"]));
        run(Command::new("openssl")
            .current_dir(&self.folder)
            .args(["ca", "-batch", "-notext", "-config", "ca.cnf"])
            .args(["-cert", "authority.pem", "-keyfile", "ca.key"])
            .args(["-in", &path("csr"), "-out", &path("crt")])
            .args(["-extfile", &path("ext")])
            .args(["-startdate", &date(from), "-enddate", &date(until)]));
        let mut pem = std::fs::read(own.join("crt")).unwrap();
        pem.extend(std::fs::read(own.join("key")).unwrap());
        private(&own.join("identity.pem"), &pem);
        std::fs::copy(self.folder.join("authority.pem"), own.join("authority.pem")).unwrap();
        std::fs::write(own.join("withdrawn"), "").unwrap();
        own
    }

    /// The files of a part with a certificate that is valid now.
    pub fn part(&self, name: &str) -> Files {
        Files::new(self.issue(name, -60, 1800)).unwrap()
    }
}

/// A program that runs; it is killed when the value is dropped, without any warning to it.
pub struct Program {
    child: Child,
    pub address: SocketAddr,
    pub identity: String,
}

impl Drop for Program {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

impl Program {
    /// Starts the program with these settings and waits until it is ready.
    pub fn start(binary: &str, settings: &str, pki: &Pki, identity: &str) -> Self {
        let (address, health) = (free(), free());
        let own = pki.issue(identity, -60, 1800);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let file = pki.folder.join(format!("settings{n}"));
        let text = format!(
            "{settings}\ntls {}\nlisten {address}\nhealth {health}\n",
            own.display()
        );
        private(&file, text.as_bytes());
        let child = Command::new(binary)
            .arg(&file)
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let program = Self {
            child,
            address,
            identity: identity.to_owned(),
        };
        for _ in 0..200 {
            if let Ok(mut socket) = TcpStream::connect(health) {
                use std::io::Read as _;
                write!(socket, "GET /readyz HTTP/1.1\r\nhost: x\r\n\r\n").unwrap();
                let mut answer = [0; 12];
                if socket.read_exact(&mut answer).is_ok() && answer.ends_with(b"200") {
                    return program;
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the program is not ready");
    }

    /// One request; `None` if no answer came.
    pub async fn ask(
        &self,
        files: &Files,
        path: &str,
        key: Option<&str>,
        body: String,
    ) -> Option<(u16, String)> {
        let to = (self.address, self.identity.clone());
        let time = Duration::from_secs(20);
        let (status, body) = post(files, to, (path, key), body, time).await?;
        Some((status, String::from_utf8(body).unwrap()))
    }
}
