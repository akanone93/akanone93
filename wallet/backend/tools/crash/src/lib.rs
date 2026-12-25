// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check over the sources for step boundaries (`VER-050`). A call that writes or sends must
//! follow, in the same function and after the writing or sending call before it, a call of
//! `step_boundary`. Comments, texts and modules under `#[cfg(test)]` are not read.
//!
//! The check knows a write or a send by its form ([`FORMS`]); a new way to call another part
//! adds its form here.

mod scan;

pub use scan::{FORMS, Missing, Scanned, scan};
