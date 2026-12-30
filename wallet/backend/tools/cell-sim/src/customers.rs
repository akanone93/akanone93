// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Customers of the simulated cell. They are written by the module `parties` itself with the keys
//! of the program `people`: registration over the network needs the app and the watch.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Module, Reading, Wire};
use kit_db::Cause;
use kit_ids::{PartyId, SystemClock, SystemRandom};
use kit_program::part::{context, hex, module_keys};
use parties::keys::LocalKeys;
use parties::{CreateRequest, Parties, PartyApi, SetLevelRequest, SetStatusRequest, op};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::release::Refused;

/// The module with the keys that `walletctl` made for the program.
fn module(keys: &Path) -> Result<Parties, Refused> {
    let (clock, random) = (Arc::new(SystemClock), Arc::new(SystemRandom));
    let text = Zeroizing::new(std::fs::read_to_string(keys.join("persons"))?);
    let (_, master) = text.trim_end().split_once(' ').ok_or("the file persons")?;
    let master = hex(master).ok_or("the file persons")?;
    let master = <[u8; 32]>::try_from(master).map_err(|_| "the file persons")?;
    let masters = BTreeMap::from([(1, Zeroizing::new(master))]);
    let own = module_keys(keys).ok_or("the file module")?;
    let keys = LocalKeys::new(masters, clock.clone(), random.clone(), 60, 60);
    let outbox = Arc::new(parties::EventOutbox);
    let settings = parties::Settings::default();
    Ok(Parties::new(
        clock,
        random,
        Arc::new(keys),
        &own.mark,
        settings,
        outbox,
    ))
}

fn admitted<O: Declared>() -> Result<Admitted<O>, Refused> {
    let mut access = O::OPERATION.access.iter();
    let system = access.find(|a| a.caller == Caller::System);
    let call = Ask::by(O::OPERATION, system.ok_or("no module may call")?)
        .from_module(Module::Onboarding)
        .call()
        .ok_or("no call")?;
    Admitted::<O>::check(&call).map_err(|_| "the call is refused".into())
}

fn read<T: Wire>(body: Value) -> Result<T, Refused> {
    T::decode(body, Reading::REQUEST).map_err(|_| "the request is refused".into())
}

/// An active person of level 1.
pub(crate) async fn person(
    keys: &Path,
    database: &kit_db::Database,
    name: &str,
) -> Result<PartyId, Refused> {
    let module = module(keys)?;
    let create = admitted::<op::Create>()?;
    let request = read::<CreateRequest>(json!({
        "kind": "PARTY_KIND_PERSON",
        "dateOfBirth": "1990-01-01",
        "names": [{"script": "PARTY_NAME_SCRIPT_LATIN", "given": name, "family": "Test"}],
    }))?;
    let mut ctx = context(database, &SystemRandom, "person").ok_or("no context")?;
    let made = ctx.transaction(Cause::operation("party.Create"), async |tx| {
        let made = module.create(tx, &create, request.clone()).await;
        made.map_err(|_| kit_db::DbError::Unavailable)
    });
    let party = made.await?.party_id;
    let level = admitted::<op::SetLevel>()?;
    let request = read::<SetLevelRequest>(json!({
        "partyId": party.to_string(), "level": "PARTY_LEVEL_LEVEL1", "reasonCode": "checked",
    }))?;
    let done = ctx.transaction(Cause::operation("party.SetLevel"), async |tx| {
        let done = module.set_level(tx, &level, request.clone()).await;
        done.map(drop).map_err(|_| kit_db::DbError::Unavailable)
    });
    done.await?;
    let status = admitted::<op::SetStatus>()?;
    let request = read::<SetStatusRequest>(json!({
        "partyId": party.to_string(), "state": "PARTY_STATE_ACTIVE", "reasonCode": "checked",
    }))?;
    let done = ctx.transaction(Cause::operation("party.SetStatus"), async |tx| {
        // The level may have made the person active already.
        drop(module.set_status(tx, &status, request.clone()).await);
        Ok::<_, kit_db::DbError>(())
    });
    done.await?;
    Ok(party)
}
