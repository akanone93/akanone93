// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The assertion of the platform, the rate of tokens, and what the interface never carries.

use identity::{IdentityError as E, IdentityPayerCodePurpose as Purpose, RenewTokenRequest};
use identity::{Settings, op};
use kit_contract::{Admitted, Assurance, Call, Caller, Channel, Declared, Device, Principal};
use kit_contract::{Halt, Session, UuidText};
use kit_ids::{CellId, Clock, DeviceId, PartyId, SessionId, SystemClock};

use crate::approvals::{request, signed, verify};
use crate::newphone::{count, module_error};
use crate::payer::{make, terms};
use crate::phone::{Phone, trusted};
use crate::sessions::{later, renew, sign_in, thumb};
use crate::world::{CELL, DEVICE, PARTY, PhoneKey, World};

/// A request of this session whose platform asserts this device and level.
fn asserted<O: Declared>(
    session: SessionId,
    key: &PhoneKey,
    (device, assurance): (&str, Assurance),
) -> Admitted<O> {
    let cell = CellId::parse(CELL).unwrap();
    let party = PartyId::parse(PARTY).unwrap();
    let token = Session::proven(session, party, thumb(key));
    let id = DeviceId::parse(device).unwrap();
    let principal = Principal::person(cell, Channel::App, Caller::Customer, token, None)
        .unwrap()
        .on_device(Device { id, assurance });
    let until = later(SystemClock.now(), 30);
    let key = UuidText::parse("01890000-0000-7000-8000-000000000002").unwrap();
    Admitted::check(&Call::new(principal, until).with_key(key)).unwrap()
}

async fn renewed(
    world: &World,
    session: SessionId,
    key: &PhoneKey,
    said: (&str, Assurance),
) -> Result<(), Halt<E>> {
    let admitted = asserted::<op::RenewToken>(session, key, said);
    let mut context = world.context();
    let sign_in = &world.sign_in;
    let request = RenewTokenRequest {};
    let done = sign_in.renew_token(&mut context, &admitted, request).await;
    done.map(drop)
}

async fn ready() -> (World, Phone, SessionId) {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    (world, phone, session)
}

fn state(world: &World) -> String {
    world
        .db
        .ask("SELECT string_agg(state, ' ') FROM identity.device")
}

fn code<T: core::fmt::Debug>(answer: Result<T, Halt<E>>) -> String {
    format!("{:?}", answer.unwrap_err())
}

// Verifies: IDN-043.
#[tokio::test(flavor = "multi_thread")]
async fn a_level_below_the_least_limits_the_phone_and_stops_money() {
    let least = Settings {
        min_assurance: 3,
        ..Settings::default()
    };
    let world = World::new().await.settle(least);
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    let key = &phone.phone_key;
    renewed(&world, session, key, (DEVICE, Assurance::Al2))
        .await
        .unwrap();
    assert_eq!(state(&world), "limited");
    assert_eq!(count(&world, "device WHERE assurance = 2"), "1");
    // No money with this phone: neither a confirmation nor a payer code.
    let content = crate::approvals::content_of(
        &crate::approvals::prepare(&world, &phone, session, "movement.Submit")
            .await
            .unwrap(),
    );
    let yes = vec![signed(&phone.approval_key, &content)];
    let refused = verify(&world, request("movement.Submit", &content, yes, 1)).await;
    let why = code(refused);
    assert!(why.contains("WLT-0015"), "{why}");
    let asked = terms(Purpose::CashOut, Some(100), None);
    let refused = make(&world, &phone, session, (1, asked)).await;
    let why = code(refused);
    assert!(why.contains("WLT-0015"), "{why}");
    assert_eq!(count(&world, "payer_code"), "0");
    // The level is reached again, and only that is given back.
    renewed(&world, session, key, (DEVICE, Assurance::Al3))
        .await
        .unwrap();
    assert_eq!(state(&world), "trusted");
}

// Verifies: IDN-028.
// Example: IDN-028/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_highest_level_in_an_assertion_replaces_no_key_and_no_phone() {
    let (world, phone, session) = ready().await;
    let stranger = PhoneKey::new();
    let said = (DEVICE, Assurance::Al3);
    let refused = renewed(&world, session, &stranger, said).await;
    assert_eq!(module_error(refused), E::DeviceNotTrusted);
    // The session ended: the claim took something away, and the own key gets no token.
    assert!(renew(&world, session, &phone.phone_key).await.is_err());
    let again = sign_in(&world, &phone).await;
    let other = ("dev_01m8qedc00e00800000000000f", Assurance::Al3);
    let refused = renewed(&world, again, &phone.phone_key, other).await;
    assert_eq!(module_error(refused), E::DeviceNotTrusted);
}

fn rate(rate: u32) -> Settings {
    Settings {
        token_rate: rate,
        ..Settings::default()
    }
}

// Verifies: IDN-059.
#[tokio::test(flavor = "multi_thread")]
async fn a_flood_of_sign_ins_leaves_room_for_renewals_and_tells_the_watch() {
    let world = World::new().await.settle(rate(5));
    let phone = trusted(&world);
    let mut sessions = Vec::new();
    for _ in 0..4 {
        sessions.push(sign_in(&world, &phone).await);
    }
    // Four of the five are for sign-ins, and no fifth one.
    let (flooded, until) = crate::phone::begin(&world).await;
    let proof = crate::phone::finger(&phone.approval_key, flooded, until);
    let refused = crate::phone::complete(&world, flooded, proof).await;
    assert!(code(refused).contains("WLT-0009"));
    let first = *sessions.last().unwrap();
    renew(&world, first, &phone.phone_key).await.unwrap();
    // The rate holds for renewals too.
    let refused = renew(&world, first, &phone.phone_key).await;
    assert!(code(refused).contains("WLT-0009"));
    assert_eq!(count(&world, "token_rate WHERE signed > 5"), "0");
    assert_eq!(
        count(&world, "signal WHERE kind = 'token_rate_reached'"),
        "1"
    );
}

// Verifies: IDN-020.
#[test]
fn the_interface_has_no_password_no_question_and_no_pin_by_message() {
    let proto = include_str!("../../../../../proto/wallet/v1/identity.proto");
    let lines: Vec<String> = proto
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("//") && line.ends_with(';'))
        .map(str::to_lowercase)
        .collect();
    assert!(lines.len() > 100);
    let never = [
        "password",
        "passphrase",
        "security_question",
        "secret_question",
        "maiden",
    ];
    for line in &lines {
        assert!(!never.iter().any(|word| line.contains(word)), "{line}");
        // A PIN travels only sealed, never as a text of its own.
        let name = line.split_whitespace().rev().nth(2).unwrap_or_default();
        let plain = ["pin", "new_pin", "old_pin", "pin_digits", "pin_code"];
        assert!(!plain.contains(&name), "{line}");
    }
    // What a message is asked for carries no PIN.
    let purposes = lines
        .iter()
        .filter(|l| l.starts_with("identity_code_purpose_"));
    assert!(purposes.clone().count() > 1);
    for purpose in purposes {
        assert!(!purpose.contains("pin"), "{purpose}");
    }
}
