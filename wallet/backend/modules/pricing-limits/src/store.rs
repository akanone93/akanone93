// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The stored part: one function for each operation, each inside the transaction of its caller.

use std::sync::Arc;

use kit_db::{DbError, Migration, RowId};
use kit_ids::{Clock, Instant, MovementId};

use crate::PricingFault;

mod commission;
mod limits;
mod personal;
mod rates;
mod remaining;

pub use commission::{CommissionBooking, Payable, Taken};
pub use limits::{LimitReached, LockedLimits, Reserved};
pub use personal::{OwnChange, OwnLimitChange, TemporaryGrant};
pub use rates::{NewRate, StoredRate, TwoPeople, UsableRate};
pub use remaining::Remaining;

/// The migrations of the module in their order.
pub const MIGRATIONS: &[Migration] = &[
    Migration::new(
        30,
        "0030_pricing_limits",
        include_str!("../../../migrations/0030_pricing_limits.sql"),
    ),
    Migration::new(
        31,
        "0031_pricing_rates",
        include_str!("../../../migrations/0031_pricing_rates.sql"),
    ),
    Migration::new(
        32,
        "0032_pricing_commission",
        include_str!("../../../migrations/0032_pricing_commission.sql"),
    ),
    Migration::new(
        33,
        "0033_pricing_personal",
        include_str!("../../../migrations/0033_pricing_personal.sql"),
    ),
    Migration::new(
        425,
        "0425_pricing_answers",
        include_str!("../../../migrations/0425_pricing_answers.sql"),
    ),
];

/// Fees, exchange and limits with their stored state. Rules come with each call, as the active
/// version that `config` reports; this module never keeps a version of its own.
#[derive(Clone)]
pub struct PricingLimits {
    clock: Arc<dyn Clock>,
}

impl PricingLimits {
    /// The module with this clock.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self { clock }
    }
}

fn row(movement: MovementId) -> RowId {
    RowId::new(movement.to_bytes())
}

/// A number that only the module has written and that does not read is a fault of the store.
fn stored_instant(ms: i64) -> Result<Instant, PricingFault> {
    Instant::from_unix_millis(ms).map_err(|_| broken("instant"))
}

fn broken(name: &'static str) -> PricingFault {
    PricingFault::Db(DbError::Form { query: name })
}
