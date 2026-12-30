// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of the start: the outbox is opened and the own build is read before the rights
//! are given up.

use std::fs::{File, OpenOptions};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use aws_lc_rs::digest::{SHA256, digest};
use kit_ids::{CellId, Clock as _, SystemClock};
use kit_program::config::{ConfigFault, Settings};
use kit_program::run::{Program, StartFault, stop_signal};
use kit_program::tls::{CertificateSource as _, FolderSource};
use kit_request::{Home, Part};
use kit_sandbox::{Network, Rules};
use proofs::Env;
use tokio::net::TcpListener;

use crate::serve::State;
use crate::server::{Server, serve};

const SETTINGS: [&str; 5] = [
    "cell.id",
    "cell.environment",
    "server.listen",
    "certificates.folder",
    "outbox.folder",
];

pub(crate) struct Sample {
    home: Home,
    listen: SocketAddr,
    certificates: PathBuf,
    outbox: File,
    build: [u8; 32],
}

impl Program for Sample {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let settings = Settings::load(&path, &SETTINGS)?;
        let invalid = ConfigFault::Invalid;
        if settings.text("cell.environment")? != "test" {
            return Err(invalid("cell.environment", "`test`: this is a simulator").into());
        }
        let cell = CellId::parse(settings.text("cell.id")?);
        let outbox = OpenOptions::new()
            .append(true)
            .create(true)
            .open(settings.path("outbox.folder")?.join("outbox"))
            .map_err(|_| invalid("outbox.folder", "a folder that can be written"))?;
        let own = std::fs::read("/proc/self/exe").map_err(|_| invalid("server", "own build"))?;
        let mut build = [0; 32];
        build.copy_from_slice(digest(&SHA256, &own).as_ref());
        Ok(Self {
            home: Home {
                cell: cell.map_err(|_| invalid("cell.id", "the ID of a cell"))?,
                env: Env::Test,
                part: Part::Shared("connector-sample"),
            },
            listen: settings.address("server.listen")?,
            certificates: settings.path("certificates.folder")?,
            outbox,
            build,
        })
    }

    fn rules(&self) -> Rules {
        Rules {
            read: vec![self.certificates.clone()],
            network: Some(Network {
                listen: vec![self.listen.port()],
                connect: Vec::new(),
            }),
            bounds: None,
        }
    }

    async fn serve(self) -> Result<(), StartFault> {
        let source = Arc::new(FolderSource::new(self.certificates));
        if source.own().is_none() || source.authority().is_none() {
            return Err(StartFault::Keys("the certificate"));
        }
        let listener = TcpListener::bind(self.listen)
            .await
            .map_err(|_| StartFault::Serve("the address cannot be used"))?;
        let started = SystemClock.now().unix_millis();
        let state = State::new(
            self.home,
            self.build,
            u64::try_from(started).unwrap_or(0),
            self.outbox,
        );
        let server = Arc::new(Server {
            source,
            home: self.home,
            state: Mutex::new(state),
        });
        tokio::select! {
            () = serve(server, listener) => {}
            () = stop_signal() => {}
        }
        Ok(())
    }
}
