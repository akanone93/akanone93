// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The fake of the sign-in passes the suite of its interface.

#![allow(clippy::unwrap_used)]

use core::future::{Future, ready};

use identity::IdentityDoor;
use identity_fake::IdentityFake;
use kit_contract::suite::Bench;

struct Fake;

impl Bench for Fake {
    type Door = IdentityDoor<IdentityFake>;

    fn stage(&self, given: &str) -> impl Future<Output = Self::Door> + Send {
        ready(IdentityDoor(IdentityFake::samples(given).unwrap()))
    }

    fn effects(&self, door: &Self::Door) -> impl Future<Output = usize> + Send {
        ready(door.0.effects())
    }
}

/// A change with an empty request has no second request of another content, so the suite
/// cannot try its key with one.
const NO_OTHER_REQUEST: [&str; 2] = [
    "identity.RenewToken: needs a second sample with another request",
    "identity.SignOut: needs a second sample with another request",
];

// Verifies: DLV-006.
#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(identity::suite::run(&Fake).await, NO_OTHER_REQUEST);
}
