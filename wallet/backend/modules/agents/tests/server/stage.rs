// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations of the samples.

use crate::world::World;

pub(crate) async fn stage(_given: String) -> World {
    World::new().await
}
