// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the window has to know of the products of a person. Savings, lending and the accounts
//! answer it. What cannot be told is `None`, and what depends on it is refused.

use core::future::Future;
use core::pin::Pin;

use kit_contract::Code;
use kit_db::{DbError, Tx};
use kit_ids::PartyId;
use kit_money::Money;

/// An answer that may wait for the database.
pub type Asked<'a, T> = Pin<Box<dyn Future<Output = Result<Option<T>, DbError>> + Send + 'a>>;

/// The products of a person and the balances of a window.
pub trait Portfolio: Send + Sync {
    /// The open products of the person that earn or cost interest.
    fn interest_bearing<'a>(&'a self, tx: &'a mut Tx<'_>, party: PartyId) -> Asked<'a, Vec<Code>>;
    /// The open products of the person in this window.
    fn window_products<'a>(
        &'a self,
        tx: &'a mut Tx<'_>,
        party: PartyId,
        window: &'a str,
    ) -> Asked<'a, Vec<Code>>;
    /// The balances of all products of a window, one for each currency, without any person.
    fn balances<'a>(
        &'a self,
        window: &'a str,
    ) -> Pin<Box<dyn Future<Output = Option<Vec<Money>>> + Send + 'a>>;
}
