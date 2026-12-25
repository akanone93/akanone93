// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The adapters that join the real modules to the ports of the engine of movements. The
//! later program takes them over; the tests of this crate run one payment through them.
//!
//! | Port of `movement` | Filled by |
//! |---|---|
//! | `Configuration` | the snapshot of `configuration` with [`Tariffs`] as its `Compile` |
//! | `Directory` | [`Receivers`], from `wallet.Get` and `party.GetMasked` |
//! | `PinCheck` | [`SignInPins`], through `identity` to the PIN service |
//! | `Ends` | [`SignInEnds`], from `identity.WatchEnded` |
//!
//! [`PinDesk`] is the `PinApi` of `identity` over the real PIN service.

mod directory;
mod ends;
mod pins;
mod rules;
pub mod text;

pub use directory::{Receivers, ReceiversParts};
pub use ends::SignInEnds;
pub use pins::{PinDesk, SignInPins};
pub use rules::Tariffs;

use core::time::Duration;

use kit_db::{Context, Database, Deadline, Digest, Principal, Request, Trace};

/// How long one call of an adapter may take.
const PATIENCE: Duration = Duration::from_secs(10);

/// A context for one call to another module, or nothing for a name that is no principal.
#[must_use]
pub fn context(database: &Database, principal: &str) -> Option<Context> {
    let request = Request {
        trace: Trace::new([1; 16]),
        hash: Digest::new([0; 32]),
        principal: Principal::parse(principal).ok()?,
    };
    Some(Context::new(database, Deadline::after(PATIENCE), request))
}
