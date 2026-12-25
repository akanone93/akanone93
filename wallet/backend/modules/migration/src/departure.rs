// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the change of mode and leaving need from other parts.

use kit_money::{Instant, Money};

use crate::ports::Work;

/// The side of a change of mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The provider of balances that answers now.
    Before,
    /// The provider that is to answer.
    After,
}

/// All balances of one wallet, one for each currency that it has.
#[derive(Debug, Clone)]
pub struct WalletBalance {
    /// The wallet.
    pub wallet: String,
    /// Its money.
    pub balances: Vec<Money>,
}

/// One file of the full export, UTF-8 CSV with a header and a line end after each record.
#[derive(Clone)]
pub struct ExportFile {
    /// The content.
    pub content: String,
}

impl core::fmt::Debug for ExportFile {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ExportFile(..)")
    }
}

/// What the owner of the data says a file must hold, counted apart from the file.
#[derive(Debug, Clone)]
pub struct ExportControl {
    /// The documented name of the file.
    pub name: String,
    /// Records without the header.
    pub records: u64,
    /// Control sums, one for each currency.
    pub sums: Vec<Money>,
    /// The control sums of the content itself, added by the owner from what it wrote.
    pub written: Vec<Money>,
}

/// What the other parts do for a change of mode and for leaving. A repeat has one effect.
pub trait Departure: Send + Sync {
    /// Stops every movement of money for this holder.
    fn freeze<'a>(&'a self, holder: &'a str) -> Work<'a, ()>;
    /// Ends the stop of this holder; money moves again only when no holder is left.
    fn thaw<'a>(&'a self, holder: &'a str) -> Work<'a, ()>;
    /// Whether any hold, or payment whose outcome is not known, is open.
    fn open_money(&self) -> Work<'_, bool>;
    /// The wallets of one side after this one, in order; none at the end.
    fn balances<'a>(&'a self, side: Side, after: &'a str) -> Work<'a, Vec<WalletBalance>>;
    /// Makes the other provider answer (`wallet.mode`). It may come again after a stop, and then
    /// changes nothing.
    fn take_effect(&self) -> Work<'_, ()>;
    /// What every file of an export must hold.
    fn export_controls<'a>(&'a self, export: &'a str) -> Work<'a, Vec<ExportControl>>;
    /// One file of the export.
    fn export_file<'a>(&'a self, export: &'a str, name: &'a str) -> Work<'a, ExportFile>;
    /// Gives a sealed part to the institution; the same name replaces it.
    fn hand_over<'a>(&'a self, export: &'a str, name: &'a str, part: &'a [u8]) -> Work<'a, ()>;
    /// The SHA-256, in hexadecimal, of the written confirmation of the institution.
    fn confirmation<'a>(&'a self, export: &'a str) -> Work<'a, Option<String>>;
    /// When the legal retention ends; none while that is not known.
    fn retention_ends(&self) -> Work<'_, Option<Instant>>;
    /// Whether money of a customer is open or moved since this time.
    fn still_moving(&self, since: Instant) -> Work<'_, bool>;
    /// Erases the data of the institution and says how many objects. It may come again after a
    /// stop, and then gives the same number.
    fn erase<'a>(&'a self, export: &'a str) -> Work<'a, u64>;
}
