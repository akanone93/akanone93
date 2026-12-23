// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Settlement-Proprietary

//! The fake of `settlement` passes the suite of its interface.

#![allow(clippy::unwrap_used)]

use core::future::{Future, ready};

use kit_contract::suite::Bench;
use settlement::SettlementDoor;
use settlement_fake::SettlementFake;

struct Fake;

impl Bench for Fake {
    type Door = SettlementDoor<SettlementFake>;

    fn stage(&self, given: &str) -> impl Future<Output = Self::Door> + Send {
        ready(SettlementDoor(SettlementFake::samples(given).unwrap()))
    }
}

// Verifies: DLV-006.
#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(settlement::suite::run(&Fake).await, Vec::<String>::new());
}
