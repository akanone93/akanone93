// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The fake of the connectors passes the suite of its interface.

#![allow(clippy::unwrap_used)]

use core::future::{Future, ready};

use connectors::ConnectorDoor;
use connectors_fake::ConnectorFake;
use kit_contract::suite::Bench;

struct Fake;

impl Bench for Fake {
    type Door = ConnectorDoor<ConnectorFake>;

    fn stage(&self, given: &str) -> impl Future<Output = Self::Door> + Send {
        ready(ConnectorDoor(ConnectorFake::samples(given).unwrap()))
    }

    fn effects(&self, door: &Self::Door) -> impl Future<Output = usize> + Send {
        ready(door.0.effects())
    }
}

// Verifies: DLV-006.
#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(connectors::suite::run(&Fake).await, Vec::<String>::new());
}
