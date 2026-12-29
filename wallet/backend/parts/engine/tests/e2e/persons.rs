// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Persons are written by the module `parties` itself with the keys of the program: a write
//! over the wire needs a watch, which this installation does not hold.

use std::sync::Arc;

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Module, Reading, Wire};
use kit_db::{Cause, DbError};
use kit_ids::{PartyId, SystemClock, SystemRandom};
use kit_testdb::TestDb;
use parties::keys::LocalKeys;
use parties::{CreateRequest, Parties, PartyApi, SetLevelRequest, SetStatusRequest, op};
use zeroize::Zeroizing;

fn module() -> Parties {
    let (clock, random) = (Arc::new(SystemClock), Arc::new(SystemRandom));
    let masters = [(1, Zeroizing::new([7; 32]))].into();
    let keys = LocalKeys::new(masters, clock.clone(), random.clone(), 60, 60);
    let settings = parties::Settings::default();
    let outbox = Arc::new(parties::EventOutbox);
    Parties::new(clock, random, Arc::new(keys), &[7; 32], settings, outbox)
}

fn admitted<O: Declared>(from: Module) -> Admitted<O> {
    let mut access = O::OPERATION.access.iter();
    let system = access.find(|a| a.caller == Caller::System).unwrap();
    let call = Ask::by(O::OPERATION, system)
        .from_module(from)
        .call()
        .unwrap();
    Admitted::<O>::check(&call).unwrap()
}

fn read<T: Wire>(body: serde_json::Value) -> T {
    T::decode(body, Reading::REQUEST).unwrap()
}

pub(crate) async fn create(db: &TestDb, nth: u32) -> PartyId {
    let database = db.open("people", kit_testdb::LIMITS);
    let (parties, asked) = (module(), admitted::<op::Create>(Module::Onboarding));
    let body = serde_json::json!({
        "kind": "PARTY_KIND_PERSON",
        "dateOfBirth": "1990-01-01",
        "names": [{
            "script": "PARTY_NAME_SCRIPT_LATIN",
            "given": format!("Ada{nth}"),
            "family": "Test",
        }],
    });
    kit_testdb::context(&database, "person")
        .transaction(Cause::operation("party.Test"), async |tx| {
            let made = parties.create(tx, &asked, read::<CreateRequest>(body.clone()));
            Ok::<_, DbError>(made.await.unwrap().party_id)
        })
        .await
        .unwrap()
}

pub(crate) async fn set_level(db: &TestDb, party: PartyId, level: &str) {
    let database = db.open("people", kit_testdb::LIMITS);
    let (parties, asked) = (module(), admitted::<op::SetLevel>(Module::Onboarding));
    let body = serde_json::json!({
        "partyId": party.to_string(), "level": level, "reasonCode": "checked",
    });
    kit_testdb::context(&database, "person")
        .transaction(Cause::operation("party.Test"), async |tx| {
            let done = parties.set_level(tx, &asked, read::<SetLevelRequest>(body.clone()));
            done.await.unwrap();
            Ok::<_, DbError>(())
        })
        .await
        .unwrap();
}

pub(crate) async fn activate(db: &TestDb, party: PartyId) {
    let database = db.open("people", kit_testdb::LIMITS);
    let (parties, asked) = (module(), admitted::<op::SetStatus>(Module::Onboarding));
    let body = serde_json::json!({
        "partyId": party.to_string(), "state": "PARTY_STATE_ACTIVE", "reasonCode": "checked",
    });
    kit_testdb::context(&database, "person")
        .transaction(Cause::operation("party.Test"), async |tx| {
            let done = parties.set_status(tx, &asked, read::<SetStatusRequest>(body.clone()));
            // A level may have made the person active already.
            drop(done.await);
            Ok::<_, DbError>(())
        })
        .await
        .unwrap();
}
