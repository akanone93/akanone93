// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every change of sign-in, session, phone and access is told, in its own transaction, and no
//! event holds a number, a key, a code or a proof.

use crate::blocking::block;
use crate::newphone::{NUMBER, count, finish, joining, with_pin};
use crate::phone::{begin, complete, finger, trusted};
use crate::world::{PhoneKey, World};

// Verifies: IDN-033, IDN-056.
#[tokio::test]
async fn changes_are_told_and_the_events_hold_no_secret() {
    let world = World::new().await;
    trusted(&world);
    // What the test wrote itself has no events.
    world.write("UPDATE identity.signal SET told = true");
    let joining = joining(&world).await;
    let world = with_pin(world, &joining);
    // A confirmation of a stranger fails and is told.
    let (session, until) = begin(&world).await;
    let stranger = finger(&PhoneKey::new(), session, until);
    assert!(complete(&world, session, stranger).await.is_err());
    finish(&world, &joining, None).await.unwrap();
    block(&world).await;

    assert_eq!(count(&world, "signal WHERE NOT told"), "0");
    let kinds = world
        .db
        .ask("SELECT string_agg(DISTINCT kind, ' ') FROM identity.kit_outbox");
    for kind in [
        "accessBlocked",
        "coolingOffStarted",
        "deviceRegistered",
        "keyChanged",
        "sessionEnded",
        "signInFailed",
        "signedIn",
    ] {
        assert!(kinds.contains(kind), "{kind} is missing in {kinds}");
    }
    let data = world
        .db
        .ask("SELECT string_agg(data, ' ') FROM identity.kit_outbox");
    let code = world.answers.codes.lock().unwrap()[0].clone();
    for secret in [NUMBER, code.as_str(), "face-statement", "dG9rZW4="] {
        assert!(!data.contains(secret), "{secret}");
    }
    assert!(!data.contains(&joining.keys.phone_key.thumbprint()));
}
