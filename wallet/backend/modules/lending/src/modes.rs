// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The two modes and what a loan provider can do (LND-001, `docs/modules/lending.md` §4).

/// Who keeps the loan (`lending.mode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// This module and the ledger.
    Native,
    /// A `loan_provider`; this module keeps a mirror.
    Connected,
}

/// What a `loan_provider` says that it can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability {
    /// Part payments.
    PartialRepayment,
    /// A quote of early settlement.
    EarlySettlementQuote,
    /// The cancellation right.
    Cancellation,
    /// Requests for help.
    Hardship,
    /// A new schedule.
    Restructure,
    /// The schedule of a loan.
    Schedule,
}

/// Who pays a loan out that a `loan_provider` keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaysOut {
    /// This system, once the lender has made the loan.
    WalletSystem,
    /// The lender: its money arrives first and is then passed on.
    Provider,
}

/// The capabilities of which an operation needs one; empty for an operation that needs none.
fn needed(operation: &str) -> &'static [Capability] {
    use Capability as C;
    match operation {
        "PrepareRepayment" => &[C::PartialRepayment, C::EarlySettlementQuote],
        "CancelLoan" => &[C::Cancellation],
        "RequestHardship" | "DecideHardship" => &[C::Hardship],
        "AcceptHardshipOption" => &[C::Restructure],
        _ => &[],
    }
}

/// Whether an operation is offered: every one in `native` mode, and in `connected` mode those
/// whose capability the provider names.
#[must_use]
pub fn offered(mode: Mode, capabilities: &[Capability], operation: &str) -> bool {
    let wanted = needed(operation);
    mode == Mode::Native || wanted.is_empty() || wanted.iter().any(|w| capabilities.contains(w))
}
