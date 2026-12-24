// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Staff persons with their security keys, and the signed lists that they bring.

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair as _};
use proofs::{
    Effect, Hash, Object, StaffContent, StaffId, StaffKey, StaffKeys, StaffKind, Text, Value, Word,
};
use wallet_pin::{List, ListChange, ListEntry, PinError, StaffEvidence};

use crate::world::{World, places, w};

pub const ADMINISTER: &str = "wallet.staff.administer";
pub const CONFIRM: &str = "wallet.identity.confirm_person";
pub const CONFIRMERS: &str = "wallet.identity.confirmers";
pub const SETTINGS: &str = "wallet.config.approve";
pub const LIFT: &str = "wallet.watch.lift";

pub struct Staff {
    pub id: StaffId,
    pub credential: Text,
    key: EcdsaKeyPair,
    pub public: [u8; 65],
}

impl Staff {
    pub fn new(number: u32) -> Self {
        let key = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).unwrap();
        let mut staff = Self {
            id: w(&format!("stf_01jv{number:022}")),
            credential: w("unset"),
            public: key.public_key().as_ref().try_into().unwrap(),
            key,
        };
        // The credential ID is written as a ceremony list writes it.
        let listed = staff.listed().write();
        staff.credential = w(listed.split(';').nth(1).unwrap());
        staff
    }

    pub fn listed(&self) -> StaffKey {
        let credential = format!("credential of {}", self.id.write());
        let days = (w("2026-01-01"), w("2028-12-31"));
        StaffKey::new(self.id.clone(), credential.as_bytes(), &self.public, days).unwrap()
    }

    /// A signature in the portal or in the safety console.
    pub fn sign(&self, content: &StaffContent, in_console: bool) -> StaffEvidence {
        let places = places();
        let place = if in_console {
            places.console
        } else {
            places.portal
        };
        let nonce = [7; 32];
        let challenge = content.challenge(&nonce).unwrap().write();
        let client = format!(
            r#"{{"type":"webauthn.get","challenge":"{challenge}","origin":"{}","crossOrigin":false}}"#,
            place.origin
        );
        let mut authenticator = Hash::of(place.rp_id.as_bytes()).as_bytes().to_vec();
        authenticator.extend([0b101, 0, 0, 0, 1]);
        let client_hash = Hash::of(client.as_bytes());
        let signed = [authenticator.as_slice(), client_hash.as_bytes()].concat();
        let signature = self.key.sign(&SystemRandom::new(), &signed).unwrap();
        StaffEvidence {
            content: content.write().unwrap().into_bytes(),
            nonce,
            credential: self.credential.clone(),
            authenticator_data: authenticator,
            client_data_json: client.into_bytes(),
            signature: signature.as_ref().to_vec(),
        }
    }
}

impl World {
    pub fn order(&self, kind: StaffKind, op: &str, object: &str, complete: &[u8]) -> StaffContent {
        StaffContent {
            kind,
            op: w(op),
            reference: w(object),
            digest: Hash::of(complete),
            effect: Effect::Neutral,
            amount: None,
            currency: None,
            to: None,
            not_before: self.clock.now(),
            expires: self.clock.at(10 * 60_000),
        }
    }

    pub fn key_list(&self, number: u64, before: Option<Hash>, staff: &[Staff]) -> ListEntry {
        let body = StaffKeys {
            n: number,
            before,
            keys: staff.iter().map(Staff::listed).collect(),
        };
        let jti = format!("skl_01jv{number:022}");
        let [first, second] = self.custodians.each_ref().map(|custodian| {
            let statement = custodian.statement(&self.clock, &jti, 1000 * 3_600_000, &body);
            statement.as_str().as_bytes().to_vec()
        });
        ListEntry {
            list: List::StaffKeyList,
            change: ListChange::Add,
            content: first,
            signatures: Vec::new(),
            co_signed: second,
        }
    }

    /// The four persons of the key ceremony, who may administer staff keys.
    pub async fn ceremony(&self) -> Vec<Staff> {
        let staff: Vec<Staff> = (1..=4).map(Staff::new).collect();
        let list = self.key_list(1, None, &staff);
        self.service.apply_entries(&[list]).await.unwrap();
        staff
    }

    /// An entry of a list with its signatures; the flag says who signs in the console.
    pub fn entry_of(
        &self,
        (list, change): (List, ListChange),
        object: &str,
        members: &[(&str, Value)],
        signers: &[(&Staff, bool)],
    ) -> ListEntry {
        let name = match list {
            List::StaffKey => "staff_key",
            List::Confirmer => "confirmer",
            List::ConnectorKey => "connector_key",
            _ => "setting",
        };
        let change_name = match change {
            ListChange::Add => "add",
            ListChange::End => "end",
        };
        let mut complete = Object::new();
        complete.put("list", Value::Text(name.into())).unwrap();
        complete
            .put("change", Value::Text(change_name.into()))
            .unwrap();
        for (member, value) in members {
            complete.put(*member, value.clone()).unwrap();
        }
        let complete = complete.write().into_bytes();
        let kind = if list == List::Setting {
            StaffKind::Config
        } else {
            StaffKind::Access
        };
        let order = self.order(kind, "staff.Change", object, &complete);
        ListEntry {
            list,
            change,
            content: complete,
            signatures: signers
                .iter()
                .map(|(staff, console)| staff.sign(&order, *console))
                .collect(),
            co_signed: Vec::new(),
        }
    }

    pub fn key_entry(
        &self,
        staff: &Staff,
        rights: &[&str],
        signers: &[(&Staff, bool)],
    ) -> ListEntry {
        let coordinate = |from: usize| {
            let part: [u8; 32] = staff.public[from..from + 32].try_into().unwrap();
            Value::Text(Hash::from(part).write())
        };
        let text = |text: String| Value::Text(text);
        let members = [
            ("kid", text(staff.credential.as_str().into())),
            ("staff", text(staff.id.write())),
            ("x", coordinate(1)),
            ("y", coordinate(33)),
            (
                "rights",
                Value::List(rights.iter().map(ToString::to_string).collect()),
            ),
            ("from", text(self.clock.now().write())),
            ("until", text(self.clock.at(100 * 24 * 3_600_000).write())),
        ];
        let object = staff.credential.as_str().to_owned();
        self.entry_of(
            (List::StaffKey, ListChange::Add),
            &object,
            &members,
            signers,
        )
    }

    /// A further staff person with these rights, entered by two of the ceremony.
    pub async fn staff(&self, number: u32, rights: &[&str], admins: &[Staff]) -> Staff {
        let staff = Staff::new(number);
        let entry = self.key_entry(&staff, rights, &[(&admins[0], false), (&admins[1], true)]);
        self.service.apply_entries(&[entry]).await.unwrap();
        staff
    }

    pub async fn setting(
        &self,
        (name, version, value): (&str, u64, &[&str]),
        signers: &[(&Staff, bool)],
    ) -> Result<u32, PinError> {
        let members = [
            ("name", Value::Text(name.into())),
            ("version", Value::Text(version.to_string())),
            (
                "value",
                Value::List(value.iter().map(ToString::to_string).collect()),
            ),
        ];
        let entry = self.entry_of((List::Setting, ListChange::Add), name, &members, signers);
        self.service.apply_entries(&[entry]).await
    }
}
