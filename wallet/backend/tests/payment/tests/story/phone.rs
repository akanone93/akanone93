// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the app and the secure hardware of a phone do: keys, the sealed PIN and the first PIN.

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use identity::{IdentityConfirmation, IdentitySealedPin};
use kit_contract::Base64;
use kit_ids::{DeviceId, PartyId, SessionId};
use payment::text::encode;
use proofs::{
    Binding, Channel as At, Entry as Act, PersonKey, PinPurpose, Shown, SignedBytes, Word as _,
};
use wallet_pin::{CallKey, Entry, GetNumber, Maker, Personal, SetPin};

use crate::pinside::{CELL, later, w};
use crate::seal::Sheet;
use crate::world::{LINES, RELEASE, World, hex};

/// A key in the secure hardware of a phone.
pub(crate) struct Key(EcdsaKeyPair);

impl Key {
    pub(crate) fn new() -> Self {
        Self(EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap())
    }

    pub(crate) fn public(&self) -> [u8; 65] {
        self.0.public_key().as_ref().try_into().unwrap()
    }

    pub(crate) fn thumbprint(&self) -> proofs::Hash {
        PersonKey::new(&self.public()).unwrap().thumbprint()
    }

    pub(crate) fn sign(&self, bytes: &[u8]) -> Vec<u8> {
        let signature = self.0.sign(&SystemRandom::new(), bytes).unwrap();
        signature.as_ref().to_vec()
    }
}

pub(crate) fn b64(bytes: &[u8]) -> Base64 {
    Base64::parse(&encode(bytes)).unwrap()
}

pub(crate) fn shown() -> String {
    Shown {
        release: w(&hex(&RELEASE)),
        language: w("en"),
        lines: proofs::Hash::from(LINES),
    }
    .write()
    .unwrap()
}

pub(crate) fn signed(content: &[u8]) -> SignedBytes {
    SignedBytes::new(&w(CELL), content, shown().as_bytes())
}

/// What the app does with a PIN: a one-time number, then the envelope to the PIN service.
pub(crate) async fn envelope(
    world: &World,
    (party, phone_key): (PartyId, &Key),
    (content, purpose): (&[u8], PinPurpose),
    pin: &str,
) -> Vec<u8> {
    let signed_hash = signed(content).hash();
    let asked = GetNumber {
        party: Some(w(&party.to_string())),
        purpose,
        signed_hash,
    };
    let number = world.pin.service.get_number(&asked).await.unwrap().number;
    let sheet = Sheet {
        v: "1".into(),
        kid: crate::keys::ENVELOPE_KEY.into(),
        cell: CELL.into(),
        env: "test".into(),
        pin: pin.into(),
        purpose: purpose.write(),
        sh: signed_hash,
        party: party.to_string(),
        // The envelope names the phone by the thumbprint of its phone key.
        device: phone_key.thumbprint().write(),
        nonce: number,
        time: crate::pinside::now().write(),
    };
    sheet.seal(&world.pin.keys.0.envelope_public)
}

pub(crate) fn sealed(key: &Key, content: &[u8], envelope: &[u8]) -> IdentityConfirmation {
    let signature = key.sign(signed(content).as_bytes());
    IdentityConfirmation::SealedPin(IdentitySealedPin {
        envelope: b64(envelope),
        content: b64(content),
        shown: b64(shown().as_bytes()),
        signature: Some(b64(&signature)),
        ussd_input: None,
        to_name: None,
    })
}

/// The first PIN, set on this phone with `PinService::set_pin`.
pub(crate) async fn first_pin(
    world: &World,
    who: (PartyId, DeviceId),
    phone_key: &Key,
    (session, pin): (SessionId, &str),
) {
    let binding = Binding {
        reference: w(&session.to_string()),
        until: later(60_000),
    };
    let entry = async |act: Act| {
        let content = proofs::content(&act, &binding, At::App).unwrap();
        let bytes = content.write().unwrap().into_bytes();
        let purpose = content.act().purpose();
        let envelope = envelope(world, (who.0, phone_key), (&bytes, purpose), pin).await;
        Entry {
            maker: Maker::Phone {
                device: w(&who.1.to_string()),
                phone_key: phone_key.thumbprint(),
            },
            envelope,
            content: bytes,
            shown: shown().into_bytes(),
        }
    };
    let first = entry(Act::PinNew).await;
    let second = entry(Act::PinAgain(proofs::Hash::of(&first.envelope))).await;
    let call = SetPin {
        party: w(&who.0.to_string()),
        first,
        second,
        present: None,
        approval: None,
        proofs: Vec::new(),
        personal: Personal::default(),
    };
    let key = CallKey::read(&world.key().to_string()).unwrap();
    world.pin.service.set_pin(&key, &call).await.unwrap();
}
