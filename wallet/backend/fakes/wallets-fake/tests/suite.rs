// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The fake of the wallets passes the suite of its interface.

#![allow(clippy::unwrap_used)]

use core::future::{Future, ready};

use kit_contract::suite::Bench;
use wallets::WalletDoor;
use wallets_fake::WalletFake;

struct Fake;

impl Bench for Fake {
    type Door = WalletDoor<WalletFake>;

    fn stage(&self, given: &str) -> impl Future<Output = Self::Door> + Send {
        ready(WalletDoor(WalletFake::samples(given).unwrap()))
    }

    fn effects(&self, door: &Self::Door) -> impl Future<Output = usize> + Send {
        ready(door.0.effects())
    }
}

// Verifies: DLV-006.
#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(wallets::suite::run(&Fake).await, Vec::<String>::new());
}
