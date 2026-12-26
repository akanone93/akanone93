// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings, the key and the database of the program.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use proofs::{Algorithm, CellId, Env, Keys, Text, Word as _};
use tokio::task::JoinHandle;
use tokio_postgres::Client;
use wallet_verify::roots::{Signer, Stamp};
use wallet_verify::{Fault, Folder};
use wallet_watch::{Keyring, Network, Outside, Settings, StaffKeys, Unseal, Watch};

use crate::server::{Served, Server};

/// One line for the operator. It never holds a secret.
pub(crate) fn say(line: &str) {
    let mut out = std::io::stderr().lock();
    writeln!(out, "{line}").ok();
}

struct Key {
    kid: Text,
    pair: EcdsaKeyPair,
}

impl Signer for Key {
    fn kid(&self) -> &Text {
        &self.kid
    }
    fn algorithm(&self) -> Algorithm {
        Algorithm::Es256
    }
    fn sign(&self, bytes: &[u8]) -> Result<Vec<u8>, Fault> {
        #[expect(
            clippy::disallowed_methods,
            reason = "the signature takes the generator of the library itself"
        )]
        let random = SystemRandom::new();
        let signature = self.pair.sign(&random, bytes).map_err(|_| Fault::Store)?;
        Ok(signature.as_ref().to_vec())
    }
}

/// No proof key: nothing sealed is opened.
struct NoProofKey;

impl Unseal for NoProofKey {
    fn open(&self, _: &[u8]) -> Result<Vec<u8>, Fault> {
        Err(Fault::Signature)
    }
}

/// No copy of the staff keys: nobody lifts.
struct NoStaffKeys;

impl StaffKeys for NoStaffKeys {
    fn signed(&self, _: &str, _: &[u8], _: &[u8]) -> bool {
        false
    }
}

/// No network of the installation: nobody is cut off, and this is said.
struct NoNetwork;

impl Network for NoNetwork {
    fn cut_off(&self, _: &str) -> Result<(), Fault> {
        Err(Fault::Store)
    }
}

fn settings(path: &PathBuf) -> Option<BTreeMap<String, String>> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut all = BTreeMap::new();
    let lines = text.lines().map(str::trim);
    for line in lines.filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let (name, value) = line.split_once('=')?;
        let known = [
            "cell.id",
            "cell.environment",
            "server.listen",
            "database.address",
            "database.name",
            "database.user",
            "certificates.folder",
            "keys.folder",
            "archive.folder",
        ];
        let name = name.trim();
        let fresh = all
            .insert(name.to_owned(), value.trim().to_owned())
            .is_none();
        if !known.contains(&name) || !fresh {
            return None;
        }
    }
    Some(all)
}

fn key(folder: &std::path::Path) -> Result<Key, &'static str> {
    let document = std::fs::read(folder.join("signing")).map_err(|_| "the signing key")?;
    let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &document);
    let kid = std::fs::read_to_string(folder.join("signing.kid")).map_err(|_| "its name")?;
    Ok(Key {
        kid: Text::read(kid.trim_end()).map_err(|_| "its name")?,
        pair: pair.map_err(|_| "the signing key")?,
    })
}

/// The keys of others: none has a source, so nothing that others sign is believed.
fn keyring(stamp: &Stamp) -> Result<Keyring, &'static str> {
    let none = || Keys::new(Vec::new()).map_err(|_| "no keys");
    Ok(Keyring {
        cell: stamp.cell.clone(),
        connectors: (stamp.clone(), none()?),
        delivery: (stamp.clone(), none()?),
        pins: (stamp.clone(), none()?),
        engine: (stamp.clone(), none()?),
        guard: (stamp.clone(), none()?),
        staff: Arc::new(NoStaffKeys),
    })
}

/// Who the watch of this cell is, and the start of every name of the cell.
fn identity(cell: &str, environment: &str) -> Result<(Stamp, String), &'static str> {
    let cell = CellId::read(cell).map_err(|_| "cell.id")?;
    let env = match environment {
        "test" => Env::Test,
        "live" => Env::Live,
        _ => return Err("cell.environment"),
    };
    let prefix = format!("spiffe://{}.{}/", cell.write(), env.write());
    let own = Text::read(&format!("{prefix}watch")).map_err(|_| "cell.id")?;
    let stamp = Stamp {
        issuer: own.clone(),
        audience: own,
        cell,
        env,
    };
    Ok((stamp, prefix))
}

/// The connection to the own database, which is local, and the task that runs it.
async fn database(
    address: &str,
    name: &str,
    user: &str,
) -> Result<(Client, JoinHandle<Result<(), tokio_postgres::Error>>), &'static str> {
    let at: SocketAddr = address.parse().map_err(|_| "database.address")?;
    if !at.ip().is_loopback() {
        return Err("database.address is not local");
    }
    let mut config = tokio_postgres::Config::new();
    config
        .host(at.ip().to_string())
        .port(at.port())
        .dbname(name)
        .user(user);
    let connected = config.connect(tokio_postgres::NoTls).await;
    let (client, connection) = connected.map_err(|_| "the database")?;
    #[expect(
        clippy::disallowed_methods,
        reason = "the connection runs as long as the program"
    )]
    let running = tokio::spawn(connection);
    Ok((client, running))
}

/// Reads the settings and serves until the database or the listener ends.
pub(crate) async fn start() -> Result<(), &'static str> {
    let path: PathBuf = std::env::args_os().nth(1).ok_or("no settings file")?.into();
    let all = settings(&path).ok_or("the settings file")?;
    let text = |name: &str| all.get(name).ok_or("a setting is missing");
    let listen: SocketAddr = text("server.listen")?
        .parse()
        .map_err(|_| "server.listen")?;
    let (stamp, prefix) = identity(text("cell.id")?, text("cell.environment")?)?;
    let ring = keyring(&stamp)?;
    let signer = key(&PathBuf::from(text("keys.folder")?))?;
    let user = all
        .get("database.user")
        .map_or("wallet_watch", String::as_str);
    let (client, connection) =
        database(text("database.address")?, text("database.name")?, user).await?;
    let outside = Outside {
        archive: Folder(PathBuf::from(text("archive.folder")?)),
        signer,
        unseal: NoProofKey,
        stamp,
        keys: ring,
    };
    let watch = Arc::new(Watch::new(client, outside, Settings::default()));
    watch
        .orders(0)
        .await
        .map_err(|_| "the orders cannot be read")?;
    for source in [
        "network",
        "operator sessions",
        "second place",
        "proof key",
        "staff keys",
    ] {
        say(&format!(
            "refused: {source}: no source in this installation"
        ));
    }
    let server = Server::bind(listen, PathBuf::from(text("certificates.folder")?), prefix)
        .await
        .ok_or("server.listen or the certificate")?;
    let handler = Arc::new(Served(watch.clone()));
    let enforce = async {
        loop {
            if watch.enforce(&NoNetwork).await.is_err() {
                say("refused: network: a part that does not confirm cannot be cut off");
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    };
    tokio::select! {
        () = server.serve(handler) => Err("the listener ended"),
        _ = connection => Err("the database ended"),
        () = enforce => Err("the work ended"),
    }
}
