// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the request layer hands on beside a call: the key of a phone without a session and
//! the signatures of two members of staff.

use identity::{BlockAccessRequest, IdentityAccessState, IdentityError as E, op};
use kit_contract::{Admitted, Call, Caller, Code, Halt, Principal, UuidText};
use kit_ids::PartyId;

use crate::phone::trusted;
use crate::sessions::{later, thumb};
use crate::world::{CELL, PARTY, PhoneKey, World};

const STRANGER: &str = "pty_01jv000000e00800000000000b";

/// A call that carries a pass of this phone key alone.
fn holding(key: &PhoneKey) -> Admitted<op::BlockAccess> {
    let cell = kit_ids::CellId::parse(CELL).unwrap();
    let channel = kit_contract::Channel::App;
    let holder = Principal::nobody(cell, channel, Caller::Customer).unwrap();
    let until = later(kit_ids::Clock::now(&kit_ids::SystemClock), 30);
    let once = UuidText::parse("01890000-0000-7000-8000-000000000001").unwrap();
    let sent = Call::new(holder.holding_phone_key(thumb(key)), until).with_key(once);
    Admitted::check(&sent).unwrap()
}

async fn block(world: &World, key: &PhoneKey, person: Option<&str>) -> Result<(), Halt<E>> {
    let request = BlockAccessRequest {
        party_id: person.map(|person| PartyId::parse(person).unwrap()),
        reason_code: Code::parse("lost_phone").unwrap(),
        read_until: None,
    };
    let mut context = world.context();
    let done = world
        .sign_in
        .block_access(&mut context, &holding(key), request)
        .await;
    done.map(|answer| assert_eq!(answer.access.state, IdentityAccessState::Blocked))
}

// Verifies: TRS-013, TRS-014.
#[tokio::test]
async fn a_trusted_phone_takes_away_the_access_of_its_own_person_only() {
    let world = World::new().await;
    let phone = trusted(&world);
    let state = "SELECT string_agg(state, ',') FROM identity.access";
    for refused in [
        block(&world, &PhoneKey::new(), None).await,
        block(&world, &phone.approval_key, None).await,
        block(&world, &phone.phone_key, Some(STRANGER)).await,
    ] {
        assert!(refused.is_err(), "{refused:?}");
    }
    assert_eq!(world.db.ask(state), "open");
    block(&world, &phone.phone_key, Some(PARTY)).await.unwrap();
    assert_eq!(world.db.ask(state), "blocked");
    // A repeat changes nothing.
    block(&world, &phone.phone_key, None).await.unwrap();
}

// Verifies: TRS-013.
#[tokio::test]
async fn an_ended_phone_takes_nothing_away() {
    let world = World::new().await;
    let phone = trusted(&world);
    world.write(
        "UPDATE identity.device SET state = 'removed', removed_reason = 'replaced',
         removed_at = now()",
    );
    let refused = block(&world, &phone.phone_key, None).await;
    assert!(refused.is_err(), "{refused:?}");
    let state = "SELECT state FROM identity.access";
    assert_eq!(world.db.ask(state), "open");
}
