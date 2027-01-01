// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The start of a connector program: its place, its certificate and its gate. It may listen for
//! the part `connector` and connect to its gate, and nothing else.

use std::marker::PhantomData;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use aws_lc_rs::digest::{SHA256, digest};
use kit_connector::{Program as Kit, Trust};
use kit_ids::CellId;
use kit_request::{Home, Part};
use kit_sandbox::{Network, Rules};
use kit_wire::config::{ConfigFault, Settings};
use kit_wire::run::{Program, StartFault, stop_signal};
use kit_wire::tls::{CertificateSource as _, FolderSource};
use proofs::{Env, Word as _};
use tokio::net::TcpListener;

use crate::Partner;
use crate::gate::ToGate;
use crate::serve::State;
use crate::server::{Door, serve};

const SETTINGS: [&str; 6] = [
    "cell.id",
    "cell.environment",
    "connector.id",
    "server.listen",
    "gate.address",
    "certificates.folder",
];

pub(crate) struct Around<P> {
    home: Home,
    connector_id: String,
    gate_part: Part,
    listen: SocketAddr,
    gate: SocketAddr,
    certificates: PathBuf,
    build: [u8; 32],
    partner: PhantomData<fn() -> P>,
}

/// The name of a program of this connector. It is made once at the start and lives as long as
/// the program, as the names that are written in the source do.
fn named(before: &str, connector: &str) -> Part {
    Part::Shared(Box::leak(format!("{before}-{connector}").into_boxed_str()))
}

fn is_name(text: &str) -> bool {
    (1..=40).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl<P: Partner> Program for Around<P> {
    fn configure() -> Result<Self, StartFault> {
        let path: PathBuf = std::env::args_os().nth(1).ok_or(ConfigFault::File)?.into();
        let settings = Settings::load(&path, &SETTINGS)?;
        let invalid = ConfigFault::Invalid;
        let cell = CellId::parse(settings.text("cell.id")?);
        let env = match settings.text("cell.environment")? {
            "test" => Env::Test,
            "live" => Env::Live,
            _ => return Err(invalid("cell.environment", "`test` or `live`").into()),
        };
        if env == Env::Live && P::MANIFEST.simulator {
            return Err(invalid("cell.environment", "`test`: this is a simulator").into());
        }
        // A payment needs the keys that prove an instruction, which this program cannot read.
        if P::MANIFEST.operations.iter().any(|o| o.value) {
            return Err(StartFault::Keys("the keys of instructions and permits"));
        }
        let connector_id = settings.text("connector.id")?.to_owned();
        if !is_name(&connector_id) {
            return Err(invalid("connector.id", "lower-case letters, digits and `-`").into());
        }
        let own = std::fs::read("/proc/self/exe").map_err(|_| invalid("server", "own build"))?;
        let mut build = [0; 32];
        build.copy_from_slice(digest(&SHA256, &own).as_ref());
        Ok(Self {
            home: Home {
                cell: cell.map_err(|_| invalid("cell.id", "the ID of a cell"))?,
                env,
                part: named("connector", &connector_id),
            },
            gate_part: named("gate", &connector_id),
            connector_id,
            listen: settings.address("server.listen")?,
            gate: settings.address("gate.address")?,
            certificates: settings.path("certificates.folder")?,
            build,
            partner: PhantomData,
        })
    }

    fn rules(&self) -> Rules {
        Rules {
            read: vec![self.certificates.clone()],
            network: Some(Network {
                listen: vec![self.listen.port()],
                connect: vec![self.gate.port()],
            }),
            bounds: None,
        }
    }

    async fn serve(self) -> Result<(), StartFault> {
        let source = Arc::new(FolderSource::new(self.certificates));
        if source.own().is_none() || source.authority().is_none() {
            return Err(StartFault::Keys("the certificate"));
        }
        let home = self.home;
        let trust = Trust {
            cell: proofs::CellId::read(&home.cell.to_string())
                .map_err(|_| StartFault::Serve("the cell"))?,
            env: home.env,
            engine: home.identity(Part::Shared("engine")),
            guard: home.identity(Part::Shared("guard")),
            program: home.identity(home.part),
            keys: proofs::Keys::new(Vec::new())
                .map_err(|_| StartFault::Keys("the keys of statements"))?,
        };
        let state = State::<P> {
            program: Kit::new(P::MANIFEST, &self.connector_id, trust),
            connector_id: self.connector_id,
            build: self.build,
            gate: ToGate {
                source: source.clone(),
                home,
                part: self.gate_part,
                address: self.gate,
            },
            partner: PhantomData,
        };
        let door = Door {
            source,
            caller: home.identity(Part::Shared("connector")),
        };
        let listener = TcpListener::bind(self.listen)
            .await
            .map_err(|_| StartFault::Serve("the address cannot be used"))?;
        tokio::select! {
            () = serve(door, Arc::new(state), listener) => {}
            () = stop_signal() => {}
        }
        Ok(())
    }
}
