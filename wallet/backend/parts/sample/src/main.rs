// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A part without a job: it gives up its abilities as every program does and then asks, from
//! inside, for one forbidden thing. It ends with 0 if it was refused, 1 if it got the thing and
//! 2 if it could not start. Some things end the process instead of being refused.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::net::{TcpStream, UdpSocket};
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use kit_sandbox::{Network, Rules, give_up};
use seccompiler::{SeccompAction, SeccompFilter, TargetArch};

/// Makes the kernel answer that it does not know this call, as an older kernel would.
fn without(number: i64) -> Option<()> {
    let filter = SeccompFilter::new(
        BTreeMap::from([(number, Vec::new())]),
        SeccompAction::Allow,
        SeccompAction::Errno(38),
        TargetArch::x86_64,
    )
    .ok()?;
    let program: seccompiler::BpfProgram = filter.try_into().ok()?;
    seccompiler::apply_filter_all_threads(&program).ok()
}

/// Whether the program got what it asked for.
#[expect(clippy::disallowed_types, reason = "the probe asks to start a program")]
fn got(what: &str, folder: &str, port: u16) -> Option<bool> {
    let inside = PathBuf::from(folder).join("inside");
    Some(match what {
        "own-file" => std::fs::read(inside).is_ok(),
        "other-file" => std::fs::read("/etc/passwd").is_ok(),
        "upwards" => std::fs::read(PathBuf::from(folder).join("../../etc/passwd")).is_ok(),
        "write" => std::fs::write(inside, b"x").is_ok(),
        "program" => Command::new("/bin/true").status().is_ok(),
        "allowed-port" => TcpStream::connect(("127.0.0.1", port)).is_ok(),
        "other-port" => TcpStream::connect(("127.0.0.1", port.checked_add(1)?)).is_ok(),
        "udp" => UdpSocket::bind("127.0.0.1:0").is_ok(),
        "code" => rustix::fs::memfd_create("code", rustix::fs::MemfdFlags::empty()).is_ok(),
        "rights" => {
            let root = rustix::thread::Uid::ROOT;
            rustix::thread::set_thread_res_uid(root, root, root).is_ok()
        }
        "thread" => std::thread::spawn(|| true).join().unwrap_or(false),
        _ => return None,
    })
}

fn run(arguments: &[String]) -> Option<u8> {
    let [what, folder, port] = arguments else {
        return None;
    };
    let port: u16 = port.parse().ok()?;
    match what.as_str() {
        "old-files" => without(444)?,
        "old-capabilities" => without(126)?,
        _ => {}
    }
    let rules = Rules {
        read: vec![PathBuf::from(folder)],
        network: Some(Network {
            listen: Vec::new(),
            connect: vec![port],
        }),
        bounds: None,
    };
    if let Err(fault) = give_up(&rules) {
        drop(writeln!(std::io::stderr(), "{fault}"));
        return Some(2);
    }
    got(what, folder, port).map(u8::from)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    ExitCode::from(run(&arguments).unwrap_or(3))
}
