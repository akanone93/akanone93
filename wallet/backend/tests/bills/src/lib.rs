// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
//! Adapters that join `payments` to the real modules. The program takes this code over.

mod movements;

pub use movements::{Desk, Movements, quoted_of, request_of, standing_of};
