// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The fake passes the suite of its interface.

#![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

use core::future::{Future, ready};

use kit_contract::suite::Bench;
use marketplace::MarketDoor;
use marketplace_fake::MarketFake;

struct Fake;

impl Bench for Fake {
    type Door = MarketDoor<MarketFake>;

    fn stage(&self, given: &str) -> impl Future<Output = Self::Door> + Send {
        ready(MarketDoor(MarketFake::samples(given).unwrap()))
    }

    fn effects(&self, door: &Self::Door) -> impl Future<Output = usize> + Send {
        ready(door.0.effects())
    }
}

/// A change with an empty request has no second request of another content, so the suite
/// cannot ask that one for the refusal of its repeat.
const NO_OTHER_REQUEST: [&str; 1] =
    ["market.CreateReferral: needs a second sample with another request"];

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(marketplace::suite::run(&Fake).await, NO_OTHER_REQUEST);
}
