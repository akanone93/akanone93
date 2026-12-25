// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations of the samples.

use crate::world::{ME, World};

pub(crate) async fn stage(_given: String) -> World {
    let world = World::new().await;
    world.agent(ME, "active");
    world
}
