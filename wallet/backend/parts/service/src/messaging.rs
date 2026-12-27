// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module `messages`. Its rules and texts come from a signed release file, its SMS go
//! through `wallet-connector`. No people are there yet: nothing is known about anybody.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aws_lc_rs::hmac;
use configuration::sign::Cell;
use kit_contract::{Language, PersonalText};
use kit_db::Database;
use kit_ids::{PartyId, Random, SystemClock};
use kit_program::part::{Common, ModuleKeys, Offer, hex};
use kit_program::run::StartFault;
use messages::{Keys, MessageModule, People, Provider, Reach, Waiting};
use proofs::Word as _;

use crate::book::Released;
use crate::connected::Connected;
use crate::signed;

/// What `messages` needs to send; without the file and the connector it sends nothing.
#[derive(Clone, Default)]
pub(crate) struct Sending {
    /// The signed release of the rules and texts, with the institution of the cell.
    pub(crate) release: Option<(PathBuf, String)>,
    /// Where `wallet-connector` listens and the connector of SMS.
    pub(crate) connector: Option<(SocketAddr, String)>,
}

/// A file that is named and does not hold keeps the program from serving.
fn book(common: &Common, sending: &Sending) -> Result<Released, StartFault> {
    let Some((file, institution)) = &sending.release else {
        return Released::none().ok_or(StartFault::Serve("the language"));
    };
    let cell = Cell {
        id: common.home.cell,
        institution: institution.clone(),
        environment: common.home.env.write(),
    };
    let signers =
        signed::trust(&common.keys, cell).ok_or(StartFault::Keys("the list of trusted keys"))?;
    Released::load(file, &signers).ok_or(StartFault::Keys("the release of the texts"))
}

/// The key in the file `connector-content`, 64 hex digits.
fn content_key(folder: &Path) -> Option<hmac::Key> {
    let text = std::fs::read_to_string(folder.join("connector-content")).ok()?;
    let key = hex(text.strip_suffix('\n').unwrap_or(&text))?;
    (key.len() == 32).then(|| hmac::Key::new(hmac::HMAC_SHA256, &key))
}

fn providers(common: &Common, sending: &Sending) -> Result<Vec<Arc<dyn Provider>>, StartFault> {
    let Some((address, connector)) = &sending.connector else {
        return Ok(Vec::new());
    };
    let key =
        content_key(&common.keys).ok_or(StartFault::Keys("the key of the hashes of contents"))?;
    let connected = Connected {
        source: common.source()?,
        home: common.home,
        address: *address,
        connector: connector.clone(),
        key,
        boundaries: kit_flow::Boundaries::default(),
    };
    Ok(vec![Arc::new(connected)])
}

struct Nobody;

impl People for Nobody {
    fn reach(&self, _: PartyId) -> Waiting<'_, Option<Reach>> {
        Box::pin(async { None })
    }
    fn name<'a>(&'a self, _: PartyId, _: &'a Language) -> Waiting<'a, Option<String>> {
        Box::pin(async { None })
    }
    fn staff_phone<'a>(&'a self, _: &'a PersonalText) -> Waiting<'a, Option<bool>> {
        Box::pin(async { None })
    }
}

pub(crate) async fn serve(
    common: Common,
    database: Database,
    keys: ModuleKeys,
    random: Arc<dyn Random>,
    sending: Sending,
) -> Result<(), StartFault> {
    common
        .check(
            messages::Storage,
            &database,
            random.as_ref(),
            messages::QUERIES,
        )
        .await?;
    let keys =
        Keys::new(&keys.mark, &keys.seal).ok_or(StartFault::Keys("the keys of the module"))?;
    let module = Arc::new(MessageModule::new(
        Arc::new(book(&common, &sending)?),
        Arc::new(Nobody),
        keys,
        providers(&common, &sending)?,
        Arc::new(SystemClock),
        random.clone(),
    ));
    let offer = Offer {
        database,
        module: messages::Storage,
        service: "wallet.v1.MessageService",
        operations: messages::OPERATIONS,
        door: move |host| messages::DbDoor(module.clone(), host),
    };
    common.serve(offer, random, std::future::pending()).await
}
