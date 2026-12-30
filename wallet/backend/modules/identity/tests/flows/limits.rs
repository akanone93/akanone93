// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `identity.attemptLimits` by network address, and the word to `risk` about a spread.

use identity::{IdentitySignInStart, Settings, StartSignInRequest, op};
use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Hash, PersonalText};

use crate::newphone::{count, register, start_by_number};
use crate::phone::{Phone, trusted};
use crate::world::{DEVICE, PhoneKey, World};

/// A public caller whose address the program at the edge has stated, or nobody.
fn from<O: Declared>(network: Option<char>) -> Admitted<O> {
    let mut call = Ask::new(O::OPERATION, Caller::Public)
        .and_then(|ask| ask.call())
        .unwrap();
    if let Some(network) = network {
        call = call.with_network(Hash::parse(&network.to_string().repeat(64)).unwrap());
    }
    Admitted::check(&call).unwrap()
}

async fn begins(world: &World, network: Option<char>, start: IdentitySignInStart) -> bool {
    let admitted = from::<op::StartSignIn>(network);
    let sign_in = &world.sign_in;
    let mut context = world.context();
    context
        .transaction_boxed(kit_db::Cause::operation("identity.StartSignIn"), |tx| {
            let (admitted, start) = (&admitted, start.clone());
            Box::pin(async move {
                let request = StartSignInRequest { start };
                let answer = sign_in.start_sign_in(tx, admitted, request).await;
                answer.map(|_| ()).map_err(|_| Stop)
            })
        })
        .await
        .is_ok()
}

struct Stop;

impl From<kit_db::DbError> for Stop {
    fn from(_: kit_db::DbError) -> Self {
        Self
    }
}

fn number(nth: u32) -> IdentitySignInStart {
    IdentitySignInStart::Phone(PersonalText::new(format!("+9997000004{nth:02}")))
}

fn limited(address_attempts: i32) -> Settings {
    Settings {
        address_attempts,
        ..Settings::default()
    }
}

// Verifies: IDN-120.
#[tokio::test]
async fn many_numbers_from_one_address_end_at_its_limit_and_one_number_at_its_own() {
    let world = World::new().await.settle(limited(3));
    trusted(&world);
    for nth in 0..3 {
        assert!(begins(&world, Some('a'), number(nth)).await);
    }
    assert!(!begins(&world, Some('a'), number(3)).await);
    let unknown = kit_ids::DeviceId::parse("dev_01m8qedc00e00800000000000f").unwrap();
    let unknown = IdentitySignInStart::DeviceId(unknown);
    assert!(!begins(&world, Some('a'), unknown).await);
    // The trusted phone behind the same address goes on.
    let known = kit_ids::DeviceId::parse(DEVICE).unwrap();
    assert!(begins(&world, Some('a'), IdentitySignInStart::DeviceId(known)).await);
    // Another address has its own count.
    assert!(begins(&world, Some('b'), number(3)).await);
    // One number from many addresses ends at the limit of the number, ten.
    for address in ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'] {
        assert!(begins(&world, Some(address), number(50)).await);
    }
    assert!(!begins(&world, Some('c'), number(50)).await);
}

// Verifies: IDN-120.
#[tokio::test]
async fn an_address_that_nobody_states_gets_no_more_room() {
    let world = World::new().await.settle(limited(2));
    assert!(begins(&world, None, number(1)).await);
    assert!(begins(&world, None, number(2)).await);
    assert!(!begins(&world, None, number(3)).await);
}

// Verifies: IDN-120.
#[tokio::test]
async fn the_address_is_kept_as_a_keyed_hash_and_only_for_its_hour() {
    let world = World::new().await;
    assert!(begins(&world, Some('d'), number(1)).await);
    let stated = "encode(key_hash, 'hex') = repeat('d', 64)";
    assert_eq!(count(&world, &format!("attempt WHERE {stated}")), "0");
    assert_eq!(count(&world, "attempt WHERE kind = 'address'"), "1");
    let cause = "SELECT kit.open_cause('test', sha256('a'), 'identity.StartSignIn', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let past = "INSERT INTO identity.attempt (kind, key_hash, window_at) \
                SELECT kind, decode(repeat('ee', 32), 'hex'), window_at - interval '2 hours' \
                FROM identity.attempt WHERE kind = 'address'";
    let role = "SET LOCAL ROLE identity_write";
    let statements = ["BEGIN", cause, role, past, "COMMIT"];
    world.db.psql("identity", &statements).unwrap();
    let forgotten = world.sign_in.forget_attempts(&mut world.context()).await;
    assert_eq!(forgotten.unwrap(), 1);
    assert_eq!(count(&world, "attempt WHERE kind = 'address'"), "1");
}

/// What `risk` was told: how often, and with which words.
fn told(world: &World) -> (String, String) {
    let of = "FROM identity.kit_outbox WHERE data LIKE '%IDENTITY_ATTEMPT_SPREAD_%'";
    let count = world.db.ask(&format!("SELECT count(*) {of}"));
    let data = world.db.ask(&format!("SELECT string_agg(data, ' ') {of}"));
    (count, data)
}

fn phone() -> Phone {
    Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    }
}

async fn tries(world: &World, keys: &Phone, nth: u32) {
    let number = format!("+9997000005{nth:02}");
    let (session, _) = start_by_number(world, &number).await;
    register(world, session, keys).await.unwrap();
}

// Verifies: IDN-120.
#[tokio::test]
async fn risk_hears_once_of_one_phone_with_many_numbers_and_never_a_number() {
    let world = World::new().await;
    let keys = phone();
    // The same number twice is one number.
    for nth in [1, 1, 2] {
        tries(&world, &keys, nth).await;
    }
    assert_eq!(told(&world).0, "0");
    for nth in 3..6 {
        tries(&world, &keys, nth).await;
    }
    let (count, data) = told(&world);
    assert_eq!(count, "1");
    assert!(data.contains("IDENTITY_ATTEMPT_SPREAD_MANY_NUMBERS"));
    assert!(!data.contains("+999"), "{data}");
}

// Verifies: IDN-120.
#[tokio::test]
async fn risk_hears_once_of_many_phones_on_one_number() {
    let world = World::new().await;
    for _ in 0..4 {
        tries(&world, &phone(), 9).await;
    }
    let (count, data) = told(&world);
    assert_eq!(count, "1");
    assert!(data.contains("IDENTITY_ATTEMPT_SPREAD_MANY_PHONES"));
    assert!(!data.contains("+999"), "{data}");
}
