// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from others. Every other part may be hostile or silent: an answer that
//! does not come is `None` and is never read as a yes.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use jiff::civil::Date;
use kit_ids::{ApplicationId, DeviceId, Instant, LoanId, MovementId, PartyId, StaffId};
use kit_money::Money;

use crate::decision::Assessment;
use crate::product::Terms;

/// An answer to come.
pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The products and settings, from `configuration`.
pub trait Catalogue: Send + Sync {
    /// What counts now.
    fn terms(&self) -> Later<'_, Option<Arc<Terms>>>;
}

/// What `parties` knows of a party.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// Whether it is `active`.
    pub active: bool,
    /// Age in full years of a person; none for an organisation.
    pub age: Option<u16>,
    /// Level.
    pub level: u8,
    /// Segments.
    pub segments: Vec<String>,
}

/// The answer of `party.CheckRight`.
#[derive(Debug)]
pub enum Right {
    /// The person holds the right.
    Held,
    /// Refused; passed on unchanged (LND-018).
    Refused(parties::PartyError),
    /// No answer.
    Unanswered,
}

/// `parties`, and whose an account is.
pub trait Parties: Send + Sync {
    /// The facts of a party.
    fn facts(&self, party: PartyId) -> Later<'_, Option<Facts>>;
    /// `party.CheckRight`: whether the person may act for the other party with this right.
    fn check_right(&self, person: PartyId, whom: PartyId, right: &'static str) -> Later<'_, Right>;
    /// Whether `party` shows the party as `deceased`; nothing where no answer comes.
    fn deceased(&self, party: PartyId) -> Later<'_, Option<bool>>;
    /// The telephone number of a party; nothing where none is known or no answer comes.
    fn telephone(&self, party: PartyId) -> Later<'_, Option<String>>;
    /// The name of a party; only its masked form leaves this module (LND-067).
    fn name(&self, party: PartyId) -> Later<'_, Option<String>>;
    /// Whether the borrower may have a payout to this wallet, account or merchant.
    fn owns_target<'a>(&'a self, borrower: PartyId, target: &'a str) -> Later<'a, Option<bool>>;
    /// The documents that the product still needs, or cannot read, by code; `refs` are those
    /// of the application.
    fn missing_documents<'a>(
        &'a self,
        borrower: PartyId,
        product: &'a str,
        refs: &'a [String],
    ) -> Later<'a, Option<Vec<String>>>;
}

/// Which app store a device has its app from.
pub trait Stores: Send + Sync {
    /// The store, or nothing where it is not known.
    fn store(&self, device: DeviceId) -> Later<'_, Option<String>>;
}

/// `consent`.
pub trait Consent: Send + Sync {
    /// `consent.Check`: whether the party consents to this purpose now.
    fn given(&self, party: PartyId, purpose: &'static str) -> Later<'_, Option<bool>>;
}

/// What `risk` is asked about.
#[derive(Clone, Copy, Debug)]
pub struct RiskAsk {
    /// Who would owe.
    pub borrower: PartyId,
    /// The application.
    pub application: ApplicationId,
    /// The asked amount.
    pub amount: Money,
}

/// The answer of `risk.Decide`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RiskAnswer {
    /// Nothing speaks against it.
    Allow,
    /// Refused.
    Refuse,
    /// Held for a person.
    Hold,
    /// The customer has to prove more.
    Challenge,
}

/// `risk`.
pub trait Risk: Send + Sync {
    /// `risk.Decide`; nothing where no answer comes in time.
    fn decide(&self, ask: RiskAsk) -> Later<'_, Option<RiskAnswer>>;
}

/// The connector `credit_bureau`.
pub trait Bureau: Send + Sync {
    /// `RequestReport`. The application is the key: a repeat asks for no second report.
    fn request_report(
        &self,
        application: ApplicationId,
        borrower: PartyId,
    ) -> Later<'_, Option<()>>;
    /// `SubmitRecords` with the removal of the record of a loan that its named borrower did
    /// not take (LND-094). The loan is the key: a repeat removes nothing more.
    fn remove_record(&self, loan: LoanId, borrower: PartyId) -> Later<'_, Option<()>>;
    /// `SubmitRecords` of one record; loan, period and number are its key, so a repeat adds
    /// nothing. Whether the bureau took it; nothing where no answer comes.
    fn submit_record<'a>(
        &'a self,
        loan: LoanId,
        borrower: PartyId,
        period: &'a str,
        number: u32,
        content: &'a str,
    ) -> Later<'a, Option<bool>>;
}

/// What a person has to look at.
pub trait Signals: Send + Sync {
    /// Raises the signal `code` about an object; raised again, it adds nothing.
    fn raise(&self, code: &'static str, about: &str);
}

/// Income and spending from the movements of a party, held for the decision.
pub trait History: Send + Sync {
    /// Reads them; asked only after consent to their assessment.
    fn read(&self, borrower: PartyId) -> Later<'_, Option<()>>;
}

/// `messages`.
pub trait Notices: Send + Sync {
    /// Sends one message that names each missing document. The application and the number are
    /// the key of the message. Whether it was taken.
    fn documents_missing<'a>(
        &'a self,
        application: ApplicationId,
        borrower: PartyId,
        number: i32,
        documents: &'a [String],
    ) -> Later<'a, bool>;
}

/// Messages of arrears and reminders, to the borrower only (LND-083, LND-084).
pub trait Reminders: Send + Sync {
    /// Sends the message of a template that states facts and ways to get help. The key makes a
    /// repeat add nothing. Whether it was taken.
    fn remind<'a>(
        &'a self,
        key: &'a str,
        borrower: PartyId,
        template: &'static str,
    ) -> Later<'a, bool>;
}

/// What the decision is made of: income and spending, the bureau report, rating and score.
pub trait Assess: Send + Sync {
    /// Gathers them. The application and its version are the key of the one `RequestDecision`
    /// to `scoring` (LND-024); nothing where the parts did not answer.
    fn assess(
        &self,
        application: ApplicationId,
        version: i32,
        borrower: PartyId,
    ) -> Later<'_, Option<Assessment>>;
}

/// The staff, as `staff` and `parties` know them.
pub trait Staff: Send + Sync {
    /// Whether the person of the staff is the party or related to it.
    fn related(&self, staff: StaffId, party: PartyId) -> Later<'_, Option<bool>>;
    /// `lending.staffLimits` of the role: zero where the role has none.
    fn limit(&self, staff: StaffId) -> Later<'_, Option<i64>>;
}

/// The documents of an offer.
pub struct Written {
    /// The fact sheet (LND-030).
    pub fact_sheet_ref: String,
    /// The contract.
    pub contract_ref: String,
}

/// `message`: the fact sheet and the contract.
pub trait Documents: Send + Sync {
    /// Sends the fact sheet to the telephone of the borrower by SMS (LND-140).
    fn text<'a>(&'a self, borrower: PartyId, fact_sheet_ref: &'a str) -> Later<'a, bool>;
    /// The guarantee of the figures that a guarantor is shown (JSON); its reference.
    fn guarantee<'a>(&'a self, borrower: PartyId, figures: &'a str) -> Later<'a, Option<String>>;
    /// Renders both from the content of an offer, in the language of the application.
    fn make<'a>(
        &'a self,
        application: ApplicationId,
        language: &'a str,
        content: &'a str,
    ) -> Later<'a, Option<Written>>;
    /// Puts the contract into the inbox (LND-036). The reference is the key: a repeat adds
    /// nothing. Whether it was taken.
    fn deliver<'a>(&'a self, borrower: PartyId, contract_ref: &'a str) -> Later<'a, bool>;
}

/// The business days of the institution.
pub trait Calendar: Send + Sync {
    /// The business date of a moment; none where it is not known.
    fn date_of(&self, at: Instant) -> Option<Date>;
    /// The minute of the institution's day; none where it is not known.
    fn minute_of_day(&self, at: Instant) -> Option<u16>;
    /// Whether the date is a business day.
    fn business(&self, date: Date) -> bool;
}

/// How a movement stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moved {
    /// Booked on this business date.
    Completed {
        /// The movement.
        movement: MovementId,
        /// The business date of completion.
        on: Date,
    },
    /// `failed`, `refused`, `cancelled` or `expired`, by that word: nothing moved.
    Ended(&'static str),
    /// Not finished.
    Pending,
}

/// What `movement` knows under a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Known {
    /// Nothing was ever received under the key.
    Absent,
    /// The movement of the key.
    Is(Moved),
}

/// A movement that this module asks for.
#[derive(Clone, Debug)]
pub struct Payment {
    /// The key: `movement` makes one movement of it, whatever is sent again.
    pub key: String,
    /// The movement type.
    pub kind: &'static str,
    /// The loan.
    pub loan: LoanId,
    /// The borrower.
    pub borrower: PartyId,
    /// The wallet, account or shop paid to, or the wallet debited.
    pub account: String,
    /// What reaches the account or is taken from it.
    pub amount: Money,
    /// The fee taken at payout.
    pub fee: Money,
    /// What a debit must leave in the wallet.
    pub floor: Money,
    /// The permission of an automatic debit.
    pub mandate: Option<String>,
}

/// `movement`: the only part that moves money.
pub trait Movements: Send + Sync {
    /// `movement.Submit`; nothing where no answer comes, which says nothing of the money.
    fn submit(&self, payment: Payment) -> Later<'_, Option<Moved>>;
    /// `movement.GetByReference` by the key; nothing where no answer comes.
    fn enquire<'a>(&'a self, key: &'a str) -> Later<'a, Option<Known>>;
    /// `movement.Submit` of a `loan_provision`, positive into the allowance. The key makes
    /// one movement of it.
    fn provision<'a>(&'a self, key: &'a str, change: Money) -> Later<'a, Option<Moved>>;
    /// A paid settlement batch: its merchant and amount; inner nothing where it is not paid.
    fn batch<'a>(&'a self, batch: &'a str) -> Later<'a, Option<Option<(PartyId, Money)>>>;
    /// The repayment that waits for its service step under this ID: inner nothing where none
    /// does (LND-069).
    fn reserved(&self, movement: MovementId) -> Later<'_, Option<Option<Received>>>;
    /// Says that the service of a reserved movement was `captured` or `released`; a repeat
    /// changes nothing.
    fn report(&self, movement: MovementId, captured: bool) -> Later<'_, Option<()>>;
    /// A payment of a loan by its ID: inner nothing where it is not completed.
    fn repayment(&self, movement: MovementId) -> Later<'_, Option<Option<Received>>>;
    /// What a wallet has available.
    fn available<'a>(&'a self, wallet: &'a str) -> Later<'a, Option<i64>>;
    /// `movement.PutMandate` under a key; the mandate, or nothing where no answer comes.
    fn put_mandate<'a>(
        &'a self,
        key: &'a str,
        loan: LoanId,
        wallet: &'a str,
        partial: bool,
    ) -> Later<'a, Option<String>>;
    /// `movement.EndMandate`; nothing where no answer comes.
    fn end_mandate<'a>(&'a self, mandate: &'a str) -> Later<'a, Option<()>>;
}

/// A payment of a loan, as `movement` holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Received {
    /// The loan that it names.
    pub loan: LoanId,
    /// What was paid.
    pub amount: Money,
    /// The business date on which it was authorised (LND-066).
    pub authorised_on: Date,
    /// Where it came from.
    pub source: String,
    /// The type under which `movement` booked it, or has reserved it.
    pub kind: Paid,
}

/// The type of a movement that pays a loan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paid {
    /// `loan_repayment`.
    Repayment,
    /// `loan_recovery`, after a write-off (LND-093).
    Recovery,
    /// `loan_cancellation`, within the right to cancel (LND-071).
    Cancellation,
}

/// What the lender answered to a repayment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accepted {
    /// It never received it under the key.
    Absent,
    /// Taken.
    Yes,
    /// Refused.
    No,
    /// Not yet decided.
    Pending,
}

/// The connector `loan_provider`, which keeps the loan in the `connected` mode.
pub trait Lender: Send + Sync {
    /// `Repay` under a key; nothing where no answer comes.
    fn repay<'a>(
        &'a self,
        key: &'a str,
        loan: LoanId,
        amount: Money,
    ) -> Later<'a, Option<Accepted>>;
    /// What became of the repayment of a key; nothing where no answer comes.
    fn repaid<'a>(&'a self, key: &'a str) -> Later<'a, Option<Accepted>>;
}
