// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Adding and removing passkeys of the portal, and what is refused.

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use identity::{AddPasskeyRequest, GetChallengeRequest, IdentityChallengeKind};
use identity::{RemovePasskeyRequest, Settings, op};
use kit_contract::{Admitted, Approved, Assurance, Base64, Call, Caller, Code, Declared, Device};
use kit_contract::{Hash, PersonalText, Principal, Session, Strength, Token, UuidText};
use kit_ids::{ApprovalId, Instant, PartyId, SessionId};
use proofs::PersonKey;

use crate::phone::trusted;
use crate::sessions::sign_in;
use crate::world::{CELL, DEVICE, ORIGIN, PARTY, PhoneKey, SITE, World, hex, public};

/// The standard text of bytes.
pub(crate) fn base64(bytes: &[u8]) -> Base64 {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let pool = (0..3).fold(0_u32, |pool, at| {
            (pool << 8) | u32::from(chunk.get(at).copied().unwrap_or(0))
        });
        for (at, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let sign = SIGNS[usize::try_from((pool >> shift) & 63).unwrap()];
            out.push(if at <= chunk.len() {
                char::from(sign)
            } else {
                '='
            });
        }
    }
    Base64::parse(&out).unwrap()
}

/// An authenticator with one passkey.
pub(crate) struct Authenticator {
    pair: EcdsaKeyPair,
    pub(crate) id: Vec<u8>,
    pub(crate) site: &'static str,
    /// Person present and checked.
    pub(crate) flags: u8,
    /// The counter that the passkey says when it is made.
    pub(crate) first: u32,
}

impl Authenticator {
    pub(crate) fn new(n: u8) -> Self {
        Self {
            pair: EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).unwrap(),
            id: vec![n; 16],
            site: SITE,
            flags: 0x05,
            first: 1,
        }
    }

    pub(crate) fn credential(&self) -> Token {
        let text = base64(&self.id);
        let text = text.as_str().trim_end_matches('=');
        Token::parse(&text.replace('+', "-").replace('/', "_")).unwrap()
    }

    fn data(&self, flags: u8, counter: u32) -> Vec<u8> {
        let mut data = digest(&SHA256, self.site.as_bytes()).as_ref().to_vec();
        data.push(flags);
        data.extend(counter.to_be_bytes());
        data
    }

    /// The attestation object in its fixed form, with the attestation `none`.
    pub(crate) fn object(&self, counter: u32) -> Vec<u8> {
        let mut data = self.data(self.flags | 0x40, counter);
        data.extend([0; 16]);
        data.extend(u16::try_from(self.id.len()).unwrap().to_be_bytes());
        data.extend(&self.id);
        let (x, y) = self.pair.public_key().as_ref()[1..].split_at(32);
        data.extend([0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20]);
        data.extend(x);
        data.extend([0x22, 0x58, 0x20]);
        data.extend(y);
        let mut bytes = b"\xa3\x63fmt\x64none\x67attStmt\xa0\x68authData\x58".to_vec();
        bytes.push(u8::try_from(data.len()).unwrap());
        bytes.extend(data);
        bytes
    }

    fn attestation(&self) -> Base64 {
        base64(&self.object(self.first))
    }

    /// The answer to a one-time number with this counter.
    pub(crate) fn answer(
        &self,
        number: &str,
        origin: &str,
        counter: u32,
    ) -> identity::IdentityPasskeyAnswer {
        let client = client("webauthn.get", number, origin);
        let data = self.data(self.flags, counter);
        let mut signed = data.clone();
        signed.extend(digest(&SHA256, &client).as_ref());
        let signature = self.pair.sign(&SystemRandom::new(), &signed).unwrap();
        identity::IdentityPasskeyAnswer {
            credential_id: self.credential(),
            authenticator_data: base64(&data),
            client_data: base64(&client),
            signature: base64(signature.as_ref()),
        }
    }
}

fn client(kind: &str, number: &str, origin: &str) -> Vec<u8> {
    format!(r#"{{"type":"{kind}","challenge":"{number}","origin":"{origin}","crossOrigin":false}}"#)
        .into_bytes()
}

/// A request of the person in the app, with an approval of the act where one is named.
pub(crate) fn asking<O: Declared>(
    session: SessionId,
    key: &PhoneKey,
    approval: Option<(u8, &str)>,
) -> Admitted<O> {
    let cell = kit_ids::CellId::parse(CELL).unwrap();
    let party = PartyId::parse(PARTY).unwrap();
    let thumb = PersonKey::new(&key.public()).unwrap().thumbprint();
    let token = Session::proven(session, party, Hash::parse(&hex(thumb.as_bytes())).unwrap());
    let approval = approval.map(|(n, act)| {
        let id = ApprovalId::parse(&format!("apr_01jv000000e0080000000000{n:02}")).unwrap();
        let content = Hash::parse(&"a".repeat(64)).unwrap();
        Approved::proven(id, Strength::Approve, Code::parse(act).unwrap(), content)
    });
    let channel = kit_contract::Channel::App;
    let principal = Principal::person(cell, channel, Caller::Customer, token, approval).unwrap();
    let principal = principal.on_device(Device {
        id: kit_ids::DeviceId::parse(DEVICE).unwrap(),
        assurance: Assurance::Al2,
    });
    let now = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis();
    let until = Instant::from_unix_millis(now + 30_000).unwrap();
    let key = UuidText::parse("01890000-0000-7000-8000-000000000001").unwrap();
    Admitted::check(&Call::new(principal, until).with_key(key)).unwrap()
}

pub(crate) async fn number(world: &World, session: SessionId) -> Result<String, String> {
    let admitted = public::<op::GetChallenge>();
    let request = GetChallengeRequest {
        kind: IdentityChallengeKind::Passkey,
        session_id: Some(session),
        pin_purpose: None,
        signed_hash: None,
    };
    let mut ctx = world.context();
    let answer = world
        .sign_in
        .get_challenge(&mut ctx, &admitted, request)
        .await;
    answer
        .map(|answer| answer.number.as_str().to_owned())
        .map_err(|halt| format!("{halt:?}"))
}

/// The request that adds the passkey of an authenticator with this number.
pub(crate) fn addition(passkey: &Authenticator, number: &str, origin: &str) -> AddPasskeyRequest {
    AddPasskeyRequest {
        credential_id: passkey.credential(),
        attestation: passkey.attestation(),
        client_data: base64(&client("webauthn.create", number, origin)),
        name: PersonalText::new("Work computer".to_owned()),
    }
}

pub(crate) async fn add(
    world: &World,
    (session, key): (SessionId, &PhoneKey),
    n: u8,
    request: AddPasskeyRequest,
) -> Result<(), String> {
    let act = "change:identity_passkey:text";
    let admitted = asking::<op::AddPasskey>(session, key, Some((n, act)));
    let mut ctx = world.context();
    let answer = world
        .sign_in
        .add_passkey(&mut ctx, &admitted, request)
        .await;
    answer.map(drop).map_err(|halt| format!("{halt:?}"))
}

fn count(world: &World, what: &str) -> String {
    world
        .db
        .ask(&format!("SELECT count(*) FROM identity.{what}"))
}

// Verifies: IDN-025.
#[tokio::test(flavor = "multi_thread")]
async fn a_passkey_of_another_site_origin_or_number_is_refused() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    let own = (session, &phone.phone_key);
    let passkey = Authenticator::new(1);
    let fresh = number(&world, session).await.unwrap();

    let mut elsewhere = Authenticator::new(1);
    elsewhere.site = "other.example";
    let mut unchecked = Authenticator::new(1);
    unchecked.flags = 0x01;
    for request in [
        addition(&passkey, &fresh, "https://other.example"),
        addition(&elsewhere, &fresh, ORIGIN),
        addition(&unchecked, &fresh, ORIGIN),
        addition(&passkey, "another-number", ORIGIN),
        AddPasskeyRequest {
            credential_id: Authenticator::new(2).credential(),
            ..addition(&passkey, &fresh, ORIGIN)
        },
    ] {
        let refused = add(&world, own, 1, request).await.unwrap_err();
        assert!(refused.contains("PASSKEY_INVALID"), "{refused}");
    }
    // One byte more, one less, one changed, and a key of another algorithm: nothing is read.
    let good = passkey.object(1);
    let key = good.len() - 77;
    let mut objects = vec![[good.clone(), vec![0]].concat()];
    objects.push(good[..good.len() - 1].to_vec());
    for at in (0..30).chain(key..key + 10).chain(key + 42..key + 45) {
        let mut changed = good.clone();
        changed[at] ^= 0x01;
        objects.push(changed);
    }
    let mut another = good.clone();
    another[key + 4] = 0x27;
    objects.push(another);
    for object in objects {
        let request = AddPasskeyRequest {
            attestation: base64(&object),
            ..addition(&passkey, &fresh, ORIGIN)
        };
        let refused = add(&world, own, 1, request).await.unwrap_err();
        assert!(refused.contains("PASSKEY_INVALID"), "{refused}");
    }
    assert_eq!(count(&world, "passkey"), "0");

    add(&world, own, 1, addition(&passkey, &fresh, ORIGIN))
        .await
        .unwrap();
    // The same request again is the same passkey; the number adds no second one.
    add(&world, own, 1, addition(&passkey, &fresh, ORIGIN))
        .await
        .unwrap();
    let second = Authenticator::new(3);
    let used = add(&world, own, 2, addition(&second, &fresh, ORIGIN)).await;
    assert!(used.unwrap_err().contains("PASSKEY_INVALID"));
    assert_eq!(count(&world, "passkey"), "1");
    assert_eq!(
        count(
            &world,
            "signal WHERE kind = 'key_changed' AND device_id IS NULL"
        ),
        "1"
    );

    // A number of another session does not count, and one that is over neither.
    let other = sign_in(&world, &phone).await;
    let theirs = number(&world, other).await.unwrap();
    let refused = add(&world, own, 2, addition(&second, &theirs, ORIGIN)).await;
    assert!(refused.unwrap_err().contains("PASSKEY_INVALID"));
    let world = world.settle(Settings {
        challenge_seconds: 1,
        ..Settings::default()
    });
    let old = number(&world, session).await.unwrap();
    std::thread::sleep(core::time::Duration::from_millis(1200));
    let refused = add(&world, own, 2, addition(&second, &old, ORIGIN)).await;
    assert!(refused.unwrap_err().contains("PASSKEY_INVALID"));
}

// Verifies: IDN-025.
#[tokio::test(flavor = "multi_thread")]
async fn a_passkey_is_removed_by_its_person_and_stays_removed() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    let own = (session, &phone.phone_key);
    let passkey = Authenticator::new(1);
    let fresh = number(&world, session).await.unwrap();
    add(&world, own, 1, addition(&passkey, &fresh, ORIGIN))
        .await
        .unwrap();
    let update = "UPDATE identity.passkey SET sign_count = 1";
    let answer = world.attempt(update).unwrap_err();
    assert!(
        answer.contains("WC003: counter of a passkey did not go up"),
        "{answer}"
    );
    let answer = world.attempt("DELETE FROM identity.passkey").unwrap_err();
    assert!(answer.contains("42501"), "{answer}");

    for (id, fine) in [
        (Authenticator::new(9).credential(), false),
        (passkey.credential(), true),
    ] {
        let admitted = asking::<op::RemovePasskey>(session, &phone.phone_key, None);
        let request = RemovePasskeyRequest { credential_id: id };
        let mut ctx = world.context();
        let answer = world
            .sign_in
            .remove_passkey(&mut ctx, &admitted, request)
            .await;
        assert_eq!(answer.is_ok(), fine, "{answer:?}");
    }
    assert_eq!(count(&world, "passkey WHERE state = 'removed'"), "1");
    let back = "UPDATE identity.passkey SET state = 'active', removed_at = NULL";
    let answer = world.attempt(back).unwrap_err();
    assert!(answer.contains("WC003: passkey is fixed"), "{answer}");
}

// Verifies: IDN-025.
#[tokio::test(flavor = "multi_thread")]
async fn a_child_and_a_switched_off_portal_get_no_passkey_and_numbers_are_paced() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    let own = (session, &phone.phone_key);
    let passkey = Authenticator::new(1);
    let fresh = number(&world, session).await.unwrap();
    world.write(&format!(
        "INSERT INTO identity.guardian (party_id, guardian_id)
         VALUES ('{}', gen_random_uuid())",
        crate::phone::row_id(PARTY)
    ));
    let refused = add(&world, own, 1, addition(&passkey, &fresh, ORIGIN)).await;
    assert!(refused.unwrap_err().contains("GUARDIAN_NEEDED"));

    let world = world.settle(Settings {
        phone_attempts: 2,
        ..Settings::default()
    });
    number(&world, session).await.unwrap();
    let paced = number(&world, session).await.unwrap_err();
    assert!(paced.contains("TOO_MANY_REQUESTS"), "{paced}");
    let world = world.settle(Settings {
        passkeys: false,
        ..Settings::default()
    });
    let refused = number(&world, session).await.unwrap_err();
    assert!(refused.contains("PASSKEY_INVALID"), "{refused}");
}
