// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The fake of the way to balances passes the suite of its interface.

#![allow(clippy::unwrap_used)]

use core::future::{Future, ready};

use kit_contract::DbStore;
use kit_contract::suite::Bench;
use wallet_provider_fake::WalletProviderFake;
use wallets::provider::{ProviderDoor, WalletProvider, suite};

struct Fake;

impl Bench for Fake {
    type Door = ProviderDoor<WalletProviderFake>;

    fn stage(&self, given: &str) -> impl Future<Output = Self::Door> + Send {
        ready(ProviderDoor(WalletProviderFake::samples(given).unwrap()))
    }

    fn effects(&self, door: &Self::Door) -> impl Future<Output = usize> + Send {
        ready(door.0.effects())
    }
}

// Verifies: VER-111, DLV-006.
#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(suite::run(&Fake).await, Vec::<String>::new());
}

// Verifies: WAL-020, DLV-006.
#[tokio::test]
async fn the_changes_of_the_caller_become_final_with_the_first_answer() {
    let fake = WalletProviderFake::samples("").unwrap();
    assert_eq!(suite::commits(&fake, &mut ()).await, Vec::<String>::new());
    let carried_out = fake.carried_out();
    assert_eq!(carried_out, ["Post", "Reverse", "PlaceHold"]);
    assert_eq!(fake.effects(), 2, "one posting and one hold");
}

/// The fake for a caller that lends the context of a real database.
// Verifies: ARC-050, DLV-006.
#[test]
fn a_caller_with_a_database_gets_the_same_fake() {
    fn takes<P: WalletProvider<Store = DbStore>>(_: &P) {}
    let fake = WalletProviderFake::samples("").unwrap();
    takes(&fake.with_store::<DbStore>());
}
