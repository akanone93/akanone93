// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A simulator of the platform for tests (`PLT-062`): the gateway with its assertions for any
//! device and level, the runtime on the phone that seals a call, the pages of USSD, and the
//! stores that `api` shares between its instances. **For tests only**; never in a program.

mod acting;
mod bank;
mod phone;
mod platform;
mod stores;
pub mod suite;
mod sure;

pub use acting::{Acting, Reached};
pub use bank::{Bank, Make, NOW, at};
pub use phone::{Phone, seal};
pub use platform::{Claims, Gateway, SimulatedPlatform};
pub use stores::{MemoryKeys, MemoryShared, Root};
