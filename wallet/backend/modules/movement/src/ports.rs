// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the engine needs from parts that it does not own: the configuration of the institution,
//! the facts of a wallet and the answer of risk and screening.

use std::sync::Arc;

use kit_db::{DbError, Tx, Work};
use kit_ids::{LedgerAccountId, PartyId, WalletId};
use kit_money::{Currency, Money};
use pricing_limits::{CheckedFees, LimitRules, LimitSide, Packs, ReferenceRates};

/// The rules that count for one movement type, currency and channel at this moment.
#[derive(Debug, Clone)]
pub struct Rules {
    /// Fee rules.
    pub fees: Arc<CheckedFees>,
    /// Tax rules of the country packs.
    pub packs: Arc<Packs>,
    /// Limits.
    pub limits: Arc<LimitRules>,
    /// Reference rates of the day.
    pub rates: ReferenceRates,
    /// Account `4000` for fees in this currency.
    pub fee_account: LedgerAccountId,
    /// Account `2500` for taxes in this currency.
    pub tax_account: LedgerAccountId,
    /// Amount from which the stronger approval is asked, if any.
    pub approve_plus_from: Option<Money>,
    /// `movement.quoteLifetime` in milliseconds.
    pub quote_lifetime_ms: i64,
    /// `movement.duplicateWindow` in milliseconds.
    pub duplicate_window_ms: i64,
}

/// Gives the rules that count now. Nothing for a type that is switched off.
pub trait Configuration: Send + Sync {
    /// The rules for this type and currency.
    fn rules(&self, movement_type: &str, currency: Currency) -> Option<Rules>;
}

/// The wallet of a customer as the engine needs it.
#[derive(Debug, Clone)]
pub struct WalletFacts {
    /// The customer to whom it belongs.
    pub owner: PartyId,
    /// The number of the wallet.
    pub number: String,
    /// The name that is shown to the payer, in the form NFC.
    pub name: String,
    /// The facts, places and counters of its limits.
    pub limits: LimitSide,
}

/// Gives the facts of the wallets of customers. Nothing for any other wallet.
pub trait Directory: Send + Sync {
    /// The facts of this wallet.
    fn wallet<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        wallet: WalletId,
    ) -> Work<'t, Option<WalletFacts>, DbError>;
}

/// What risk and screening say of a movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screened {
    /// Nothing speaks against it.
    Clear,
    /// Refused. The reason is never told.
    Refused,
    /// No answer could be had; the movement does not continue (MOV-014).
    Missing,
}

/// Risk and screening.
pub trait Screening: Send + Sync {
    /// Judges a movement from this source to this destination.
    fn screen<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        source: PartyId,
        destination: PartyId,
        amount: Money,
    ) -> Work<'t, Screened, DbError>;
}
