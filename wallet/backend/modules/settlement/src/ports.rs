// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from others. Every answer is checked before it is used; a part that
//! does not answer is unknown, and unknown is never a yes. This module books nothing itself.

use core::future::Future;

use kit_contract::{Confirmation, Principal};
use kit_db::Tx;
use kit_ids::Instant;
use kit_money::Ppm;

use crate::SettlementLineKind;

/// A part gave no answer that can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoAnswer;

/// One line of the ledger account of a counterparty. `net` is what it has changed there.
#[derive(Debug, Clone)]
#[expect(missing_docs, reason = "the fields of `batch_line`, settlement.md 2.3")]
pub struct Line {
    pub seq: i64,
    pub kind: SettlementLineKind,
    pub movement_id: String,
    pub relates_to: Option<String>,
    pub reference: String,
    pub order_reference: Option<String>,
    pub shop_id: Option<String>,
    pub gross: i64,
    pub fee: i64,
    pub tax: i64,
    pub net: i64,
    pub commission: Option<i64>,
    /// When the ledger posted it.
    pub posted_at: Instant,
}

/// The lines of an account from one number on, with the balance before and after them.
#[derive(Debug, Clone)]
#[expect(missing_docs, reason = "named after the ledger")]
pub struct Statement {
    pub account_id: String,
    pub currency: String,
    pub opening: i64,
    pub closing: i64,
    pub lines: Vec<Line>,
}

/// What the ledger holds of a party besides its account: reserve on `2220`, debt on `1320`.
#[derive(Debug, Clone, Copy)]
#[expect(missing_docs, reason = "see above")]
pub struct Balances {
    pub reserve: i64,
    pub debt: i64,
}

/// The movements of a cut-off and the hold over the payout.
#[derive(Debug)]
#[expect(missing_docs, reason = "minor units of the currency of the batch")]
pub struct Booking<'a> {
    pub batch_id: &'a str,
    pub party_id: &'a str,
    pub currency: &'a str,
    pub reserve_release: i64,
    pub reserve_keep: i64,
    pub debt_recovery: i64,
    pub hold: i64,
}

/// A payout with the proof of class `rule`: the inputs from which the watch computes it again.
/// Where two people had to sign, their names travel with it.
#[derive(Debug, Clone)]
#[expect(missing_docs, reason = "settlement.md 4.1")]
pub struct PayOrder {
    /// The same order under the same key is the same payment, never a second one.
    pub key: String,
    /// The batch as it is stored: version, range, sums and hash of the lines.
    pub batch: crate::SettlementBatch,
    pub pay_to: String,
    pub destination_id: String,
    pub amount: i64,
    pub signers: Option<(String, String)>,
}

/// What `movement` says about a payout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payment {
    /// Carried out, with the amount that has moved.
    Completed {
        /// The movement.
        movement_id: String,
        /// The amount that it has moved.
        amount: i64,
    },
    /// Under way.
    Pending {
        /// The movement.
        movement_id: String,
    },
    /// Certainly not carried out.
    Failed {
        /// The movement, if one was made.
        movement_id: Option<String>,
        /// A code.
        reason: String,
    },
    /// Carried out and then sent back by the bank.
    Returned {
        /// The movement.
        movement_id: String,
    },
    /// Nothing was ever submitted under this key.
    NotSent,
    /// Nobody knows.
    Unknown,
}

/// An entry of the register of the guard.
#[derive(Debug, Clone)]
#[expect(missing_docs, reason = "guard.md 2.5")]
pub struct Destination {
    pub destination_id: String,
    pub counterparty: String,
    pub party_id: String,
    pub active: bool,
    pub ended: bool,
    /// Time from which it can be used.
    pub usable_from: Option<Instant>,
}

/// An account to register, with the confirmation of its owner exactly as it came.
#[derive(Debug)]
#[expect(missing_docs, reason = "the request of `SetPayoutAccount`")]
pub struct Registration<'a> {
    pub key: &'a str,
    pub counterparty: &'a str,
    pub party_id: &'a str,
    pub account_id: &'a str,
    pub confirmation: &'a Confirmation,
}

/// The state of a counterparty at its own module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "plain")]
pub enum Standing {
    Active,
    Suspended,
    Unknown,
}

/// A decision of two people about batches.
#[derive(Debug)]
pub struct Decision<'a> {
    /// The first signature.
    pub first: &'a str,
    /// The second signature, of another person.
    pub second: &'a str,
    /// The batches, signed as one list.
    pub batch_ids: &'a [String],
    /// Their total.
    pub total: i64,
    /// The total is above `staff.moneyStep`: class `S3`, one signer in the safety console.
    pub above_step: bool,
}

/// The settings in force for a currency.
#[derive(Debug, Clone)]
pub struct Terms {
    /// Today, as `YYYY-MM-DD`, in the zone of the institution.
    pub business_date: String,
    /// `staff.moneyStep`: above it two people decide.
    pub money_step: i64,
    /// `settlement.instantPerDay`.
    pub instant_per_day: u32,
    /// Within this many days a schedule needs a date.
    pub schedule_days: u32,
    /// `settlement.warnings`: an account is new for this many days.
    pub new_account_days: u32,
    /// `settlement.warnings`: more than this many times the average.
    pub average_factor: u32,
    /// `settlement.warnings`: of this many batches.
    pub average_of: u32,
    /// `settlement.warnings`: refunds and chargebacks above this share of the payments.
    pub refund_share: Ppm,
    /// When a payout at once arrives.
    pub arrival: Instant,
    /// `settlement.exceptionDeadline`, counted from now.
    pub exception_due: Instant,
}

/// Everything outside the module. `ledger`, `movement`, `guard`, `staff`, the modules of the
/// counterparties, the fees and the settings.
pub trait Outside: crate::sides::Sides {
    /// The lines from `from_seq` on, posted before `until`: the answer ends in front of the
    /// first line that was not, so that it has no gap. `closing` is the balance after it.
    fn lines(
        &self,
        account_id: &str,
        from_seq: i64,
        until: Option<i64>,
    ) -> impl Future<Output = Result<Statement, NoAnswer>> + Send;
    /// Reserve and debt of a party.
    fn balances(
        &self,
        party_id: &str,
        currency: &str,
    ) -> impl Future<Output = Result<Balances, NoAnswer>> + Send;
    /// Books the movements of a cut-off and places the hold, all **in this transaction**, and
    /// returns their IDs. It refuses if a balance is not what it was.
    fn book(
        &self,
        tx: &mut Tx<'_>,
        booking: &Booking<'_>,
    ) -> impl Future<Output = Result<Vec<String>, NoAnswer>> + Send;
    /// Submits a payout.
    fn pay(&self, order: &PayOrder) -> impl Future<Output = Payment> + Send;
    /// What became of the payout under this key.
    fn payment(&self, key: &str) -> impl Future<Output = Payment> + Send;
    /// Hands an account to the register; `None` if it does not know the account.
    fn register(
        &self,
        order: &Registration<'_>,
    ) -> impl Future<Output = Result<Option<Destination>, NoAnswer>> + Send;
    /// One entry of the register; `None` if there is none.
    fn destination(
        &self,
        destination_id: &str,
    ) -> impl Future<Output = Result<Option<Destination>, NoAnswer>> + Send;
    /// Ends an entry.
    fn end_destination(
        &self,
        destination_id: &str,
    ) -> impl Future<Output = Result<Destination, NoAnswer>> + Send;
    /// The wallet of a counterparty.
    fn wallet_of(
        &self,
        counterparty: &str,
        currency: &str,
    ) -> impl Future<Output = Option<String>> + Send;
    /// The state of a counterparty.
    fn standing(&self, counterparty: &str) -> impl Future<Output = Standing> + Send;
    /// Whether this caller may act for the counterparty.
    fn acts_for(
        &self,
        principal: &Principal,
        counterparty: &str,
    ) -> impl Future<Output = bool> + Send;
    /// Checks both signatures, their rights and the second look (`STF-030`, `STF-033`,
    /// `SAF-043`). Anything that cannot be checked is `false`.
    fn may_decide(&self, decision: &Decision<'_>) -> impl Future<Output = bool> + Send;
    /// The charge of a payout at once of this amount.
    fn charge(
        &self,
        counterparty: &str,
        currency: &str,
        amount: i64,
    ) -> impl Future<Output = Option<i64>> + Send;
    /// Whether a schedule has a date within the given days.
    fn scheduled(&self, schedule: &str, within_days: u32) -> impl Future<Output = bool> + Send;
    /// The end of the business day that lies `days_back` business days back, in the zone of
    /// the institution; `None` if the days cannot be read.
    fn business_day_end(
        &self,
        currency: &str,
        days_back: u32,
    ) -> impl Future<Output = Option<Instant>> + Send;
    /// The next time of this schedule; `None` if it cannot be read.
    fn next_payout(&self, schedule: &str) -> impl Future<Output = Option<Instant>> + Send;
    /// The settings; `None` if they cannot be read.
    fn terms(&self, currency: &str) -> impl Future<Output = Option<Terms>> + Send;
}
