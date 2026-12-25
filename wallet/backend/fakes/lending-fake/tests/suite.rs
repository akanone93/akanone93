// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The fake passes the suite of its interface.

#![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

use core::future::{Future, ready};

use kit_contract::suite::Bench;
use lending::LendingDoor;
use lending_fake::LendingFake;

struct Fake;

impl Bench for Fake {
    type Door = LendingDoor<LendingFake>;

    fn stage(&self, given: &str) -> impl Future<Output = Self::Door> + Send {
        ready(LendingDoor(LendingFake::samples(given).unwrap()))
    }

    fn effects(&self, door: &Self::Door) -> impl Future<Output = usize> + Send {
        ready(door.0.effects())
    }
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(lending::suite::run(&Fake).await, Vec::<String>::new());
}
