// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Persons in the database of the program under test.

use std::collections::BTreeMap;
use std::sync::Arc;

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Module, Reading, Value, Wire};
use kit_ids::{SystemClock, SystemRandom};
use kit_testdb::TestDb;
use parties::keys::LocalKeys;
use parties::{CreateRequest, Parties, PartyApi, op};
use zeroize::Zeroizing;

/// A person, made as the program itself would with the keys of its files.
pub async fn stored(db: &TestDb, born: &str) -> String {
    let database = db.open("people", kit_testdb::LIMITS);
    let (clock, random) = (Arc::new(SystemClock), Arc::new(SystemRandom));
    let masters = BTreeMap::from([(1, Zeroizing::new([9; 32]))]);
    let keys = LocalKeys::new(masters, clock.clone(), random.clone(), 60, 60);
    let (keys, settings) = (Arc::new(keys), parties::Settings::default());
    let outbox = Arc::new(parties::EventOutbox);
    let parties = Parties::new(clock, random, keys, &[7; 32], settings, outbox);
    let access = op::Create::OPERATION.access.iter();
    let system = access.into_iter().find(|a| a.caller == Caller::System);
    let call = Ask::by(op::Create::OPERATION, system.unwrap())
        .from_module(Module::Onboarding)
        .call()
        .unwrap();
    let admitted = Admitted::<op::Create>::check(&call).unwrap();
    let body = Value::from_iter([
        ("kind", Value::from("PARTY_KIND_PERSON")),
        ("dateOfBirth", Value::from(born)),
        (
            "names",
            Value::from(vec![Value::from_iter([
                ("script", "PARTY_NAME_SCRIPT_LATIN"),
                ("given", "Given"),
                ("family", "Family"),
            ])]),
        ),
    ]);
    let mut ctx = kit_testdb::context(&database, "person");
    ctx.transaction(kit_db::Cause::operation("party.Test"), async |tx| {
        let request = CreateRequest::decode(body.clone(), Reading::REQUEST).unwrap();
        let made = parties.create(tx, &admitted, request).await;

        Ok::<_, kit_db::DbError>(made.map(|made| made.party_id.to_string()).ok())
    })
    .await
    .unwrap()
    .unwrap()
}
