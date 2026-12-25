// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Company software under attack: who it is, what it may, and that persons approve what it
//! pays.

#![expect(
    clippy::disallowed_methods,
    reason = "a test builds what the request layer would have proven"
)]

use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use business::SoftwareCall;
use kit_contract::testing::COMPANY;
use kit_contract::{
    ActingFor, Approval, Assurance, Body, Call, Caller, Channel, Code, Device, EntityRef, Halted,
    Hash, Principal, Session, UuidText,
};
use kit_flow::Boundaries;
use kit_ids::{CellId, DeviceId, Instant, PartyId, SessionId};
use serde_json::{Value, json};

use crate::asking::refused;
use crate::crash::Dies;
use crate::world::{World, caller, id};

pub(crate) fn public_key(letter: &str) -> String {
    letter.repeat(124)
}

impl World {
    /// Adds software with a key, with the confirmation of a second administrator.
    pub(crate) async fn software(&self, key: u32, letter: &str) -> String {
        let print = self.one(&format!(
            "SELECT encode(sha256(decode('{}', 'base64')), 'hex')",
            public_key(letter)
        ));
        let request = json!({ "keyFingerprint": print, "allowedAddresses": ["192.0.2.7"],
            "rights": [{ "service": "BUSINESS_RIGHT_SERVICE_PAYMENTS",
                "actions": ["BUSINESS_ACTION_CREATE"], "allAccounts": true,
                "maxAmount": { "currencyCode": "XAF", "minorUnits": "5000" } }] });
        let ask = caller("CreateTechnicalUser").showing(&[Approval::ApprovePlus]);
        let asked = self.ask(&ask, "CreateTechnicalUser", key, request).await;
        let asked = asked.unwrap();
        assert_eq!(self.one("SELECT count(*) FROM business.software_call"), "0");
        self.second_approves(key + 1, &asked).await.unwrap();
        self.one(&format!(
            "SELECT party_id FROM business.technical_user WHERE key_fingerprint = '{print}'"
        ))
    }

    pub(crate) async fn signs(
        &self,
        letter: &str,
        address: &str,
        at: Instant,
        key: &str,
    ) -> Option<PartyId> {
        let call = SoftwareCall {
            public_key: public_key(letter),
            address: address.to_owned(),
            signed_at: at,
            key: key.to_owned(),
            body: Hash::parse(&"0".repeat(64)).unwrap(),
            signature: b"signed".to_vec(),
        };
        let mut context = self.context();
        self.module.software_call(&mut context, &call).await.ok()
    }

    /// The database's clock, shifted by these seconds.
    pub(crate) fn now(&self, shift: i32) -> Instant {
        let text = self.one(&format!(
            "SELECT business.utc(clock_timestamp() + make_interval(secs => {shift}))"
        ));
        Instant::parse(&text).unwrap()
    }

    pub(crate) async fn api_pays(
        &self,
        party: &str,
        key: u32,
        units: u32,
    ) -> Result<Value, String> {
        let request = json!({ "sourceWallet": id("wal", "a"), "targetId": id("xac", "a"),
            "amount": { "currencyCode": "XAF", "minorUnits": units.to_string() } });
        self.api(party, key, "ApiCreatePayment", request).await
    }

    /// A call of the interface for software, as the request layer would prove it.
    pub(crate) async fn api(
        &self,
        party: &str,
        key: u32,
        name: &str,
        request: Value,
    ) -> Result<Value, String> {
        let session = Session::proven(
            SessionId::parse("ses_01jv000000e00800000000000e").unwrap(),
            PartyId::parse(party).unwrap(),
            Hash::parse(&"0".repeat(64)).unwrap(),
        );
        let device = Device {
            id: DeviceId::parse("dev_01jv000000e00800000000000d").unwrap(),
            assurance: Assurance::Al3,
        };
        let at_cell = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
        let firm = EntityRef::parse(COMPANY).unwrap();
        let no_rights: [Code; 0] = [];
        let principal =
            Principal::person(at_cell, Channel::Partner, Caller::Business, session, None)
                .unwrap()
                .on_device(device)
                .acting(ActingFor::proven(firm, no_rights));
        let deadline = Instant::parse("2027-01-01T00:00:00.000Z").unwrap();
        let nonce = format!("00000000-0000-4000-8000-{key:012}");
        let sent = Call::new(principal, deadline).with_key(UuidText::parse(&nonce).unwrap());
        match self.call(&sent, name, Body::new(request)).await {
            Ok(body) => Ok(body.into_value()),
            Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
            Err(Halted::Unknown(unknown)) => Err(format!("unknown {}", unknown.code())),
        }
    }
}

impl World {
    /// `ApiGetStatus` as this software.
    pub(crate) async fn software_asks(
        &self,
        party: &str,
        key: u32,
        request: Value,
    ) -> Result<Value, String> {
        self.api(party, key, "ApiGetStatus", request).await
    }
}

// Verifies: BUS-100, BUS-101, BUS-015.
// Example: BUS-101/a.
#[tokio::test(flavor = "multi_thread")]
async fn software_is_known_by_its_key_and_its_payments_wait_for_persons() {
    let world = World::three().await;
    let party = world.software(1, "A").await;
    let at = world.now(0);
    let taken = world.signs("A", "192.0.2.7", at, "one").await;
    assert_eq!(taken.map(|p| p.to_string()), Some(party.clone()));
    // The same call again, another address, a foreign key, a time too far off.
    assert!(world.signs("A", "192.0.2.7", at, "one").await.is_none());
    assert!(world.signs("A", "192.0.2.8", at, "two").await.is_none());
    assert!(world.signs("B", "192.0.2.7", at, "two").await.is_none());
    let old = world.now(-400);
    assert!(world.signs("A", "192.0.2.7", old, "two").await.is_none());
    let forged = world
        .as_module("UPDATE business.technical_user SET allowed_addresses = ARRAY['192.0.2.8']");
    assert!(forged.unwrap_err().contains("permission denied"));

    refused(world.api_pays(&party, 10, 5001).await, "WLT-2181");
    let done = world.api_pays(&party, 11, 4000).await.unwrap();
    assert_eq!(done["state"], "BUSINESS_ORDER_STATE_WAITING");
    assert_eq!(world.api_pays(&party, 11, 4000).await.unwrap(), done);
    refused(world.api_pays(&party, 11, 3000).await, "WLT-0007");
    assert_eq!(world.one("SELECT count(*) FROM business.orders"), "1");
    assert_eq!(
        world.one("SELECT requirement ->> 'total' FROM business.orders"),
        "2"
    );
    // A person is no software, and the software is no person.
    let person = kit_contract::testing::PERSON;
    refused(world.api_pays(person, 12, 100).await, "WLT-2181");

    let technical = world.one("SELECT id FROM business.technical_user");
    let revoke = json!({ "technicalUserId": technical });
    world.does("RevokeTechnicalUser", 20, revoke).await.unwrap();
    assert!(
        world
            .signs("A", "192.0.2.7", world.now(0), "three")
            .await
            .is_none()
    );
    refused(world.api_pays(&party, 11, 4000).await, "WLT-2181");
}

// Verifies: BUS-101.
#[tokio::test(flavor = "multi_thread")]
async fn software_rights_need_a_ceiling_and_never_approve() {
    let world = World::three().await;
    for (key, action) in [
        (1, "BUSINESS_ACTION_APPROVE"),
        (2, "BUSINESS_ACTION_CREATE"),
    ] {
        let request = json!({ "keyFingerprint": "a".repeat(64),
            "allowedAddresses": ["192.0.2.7"],
            "rights": [{ "service": "BUSINESS_RIGHT_SERVICE_PAYMENTS", "actions": [action],
                "allAccounts": true }] });
        let ask = caller("CreateTechnicalUser").showing(&[Approval::ApprovePlus]);
        let done = world.ask(&ask, "CreateTechnicalUser", key, request).await;
        refused(done, "WLT-0002");
    }
    assert_eq!(world.one("SELECT count(*) FROM business.change"), "0");
}

// Verifies: BUS-101.
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_of_software_survives_a_stop_at_every_step() {
    let mut died = 0;
    for step in 0.. {
        let world = World::three().await;
        let party = world.software(1, "A").await;
        let mortal = Arc::new(Dies {
            left: AtomicU32::new(step),
        });
        let mut watched = world.clone();
        watched.module = world.module.clone().watched_by(Boundaries::watched(mortal));
        let payer = party.clone();
        let first = tokio::spawn(async move { watched.api_pays(&payer, 11, 4000).await }).await;
        if first.is_ok() {
            break;
        }
        died += 1;
        world.api_pays(&party, 11, 4000).await.unwrap();
        let made = "SELECT count(*) || ' ' || min(state) FROM business.orders";
        assert_eq!(world.one(made), "1 waiting", "step {step}");
    }
    assert!(died > 0, "no boundary");
}
