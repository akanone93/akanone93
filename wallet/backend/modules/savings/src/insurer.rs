// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the connector type `insurance` says, as far as savings needs it. The insurer decides;
//! the module shows.

use jiff::civil::Date;
use kit_ids::{Instant, PrivateTextId, SavingsId};
use kit_money::{Currency, Money};

/// One transaction of an investment.
#[derive(Clone, Debug)]
pub struct HoldingTransaction {
    /// The provider.
    pub provider: String,
    /// The instrument.
    pub instrument: String,
    /// `buy`, `sell`, `income` or `fee`.
    pub kind: String,
    /// The day of the trade.
    pub traded_on: Date,
    /// The quantity, as a decimal number.
    pub quantity: String,
    /// The amount.
    pub amount: Money,
    /// Documents, by their UUIDs.
    pub documents: Vec<String>,
}

/// A product of an insurer.
#[derive(Clone, Debug)]
pub struct InsuranceProduct {
    /// The insurer.
    pub insurer: String,
    /// The product.
    pub product: String,
    /// The currency of its premiums.
    pub currency: Currency,
    /// The version of what must be shown before a sale.
    pub disclosure_version: u32,
    /// The documents of that version, by their UUIDs.
    pub documents: Vec<String>,
    /// The cancellation period in days.
    pub cancellation_days: u32,
    /// Whether further premiums can be paid.
    pub renews: bool,
}

/// The price of a policy for one person.
#[derive(Clone, Debug)]
pub struct Offer {
    /// The reference of the insurer.
    pub quote_ref: String,
    /// One premium.
    pub premium: Money,
    /// What is covered at most.
    pub cover: Money,
    /// `daily`, `weekly` or `monthly`; others cannot be sold.
    pub frequency: String,
    /// First day of cover.
    pub starts_on: Date,
    /// Last day of cover.
    pub ends_on: Date,
    /// What is not covered, in the words of the insurer.
    pub exclusions: Vec<String>,
    /// Until when the price holds.
    pub expires_at: Instant,
}

/// Where a policy stands at the insurer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverState {
    /// It has never heard of it.
    Absent,
    /// Accepted, still being checked; no cover yet.
    Checking,
    /// Covered.
    Active,
    /// Refused.
    Refused,
    /// Ended for an unpaid premium.
    Lapsed,
    /// Cancelled.
    Cancelled,
    /// The cover has ended.
    Ended,
}

/// A policy as the insurer holds it.
#[derive(Clone, Copy, Debug)]
pub struct Cover {
    /// Its state.
    pub state: CoverState,
    /// The premium it was made with.
    pub premium: Money,
    /// Last day covered by what is paid.
    pub covered_until: Date,
    /// When the next premium is due.
    pub next_premium_on: Option<Date>,
    /// Until when it can be cancelled with the whole premium back.
    pub free_cancel_until: Date,
}

/// The answer to a cancellation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cancellation {
    /// Cancelled; money back arrives as a payment of the insurer.
    Done,
    /// The terms do not allow it.
    Refused,
}

/// A claim or an addition to it.
#[derive(Clone, Debug)]
pub struct ClaimSent {
    /// The claim, by its UUID.
    pub claim: String,
    /// The policy.
    pub policy: SavingsId,
    /// The day of the event.
    pub event: Date,
    /// The answers, as a private text.
    pub answers: PrivateTextId,
    /// The photographs, by their UUIDs.
    pub photos: Vec<String>,
}

/// Where a claim stands at the insurer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimReport {
    /// It has never heard of it.
    Absent,
    /// Received.
    Received,
    /// More is asked.
    InformationNeeded,
    /// Accepted.
    Accepted,
    /// Declined.
    Declined,
    /// Paid.
    Paid,
    /// Closed without an answer.
    Closed,
}

/// What the insurer says of a claim.
#[derive(Clone, Copy, Debug)]
pub struct ClaimFacts {
    /// Its state.
    pub state: ClaimReport,
    /// What it pays, once decided.
    pub amount: Option<Money>,
}
