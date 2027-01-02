// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What automatic payment and direct debits need of other parts.

use crate::PaymentSource;
use crate::ports::{Answered, QuoteAsk, Quoted};
use core::future::Future;
use kit_contract::{Admitted, Base64, Declared, Halted, PersonalText, UuidText};
use kit_ids::{CalendarDate, Instant, MandateId, MerchantId};
use kit_money::Money;

/// The terms of the mandate of an automatic payment, for `movement.PutMandate`. The person
/// has to have confirmed exactly these: an adapter whose confirmation does not cover source,
/// biller, reference and limit refuses (PMT-042).
#[derive(Clone, PartialEq, Eq)]
pub struct AutoTerms {
    /// From.
    pub source: PaymentSource,
    /// The biller that is paid.
    pub biller_id: String,
    /// The `xac_` reference that is paid.
    pub reference_ref: String,
    /// The most that one run may pay.
    pub most: Money,
    /// The mandate that ends with the new one.
    pub replaces: Option<String>,
}

/// What `movement.PutMandate` answered.
#[derive(Clone)]
pub struct Mandated {
    /// The ID that the person confirmed.
    pub mandate_id: String,
    /// Whose mandate it is.
    pub party_id: String,
    /// The module that owns it.
    pub owner: String,
    /// The terms as `movement` took them.
    pub terms: AutoTerms,
}

/// The terms of the mandate of a program, for `movement.PutMandate`. The person has to have
/// confirmed exactly these with the stronger approval (PMT-100).
#[derive(Clone, PartialEq, Eq)]
pub struct ProgramTerms {
    /// The mandate as the person has confirmed it.
    pub mandate_id: MandateId,
    /// The name by which the person knows the program.
    pub name: PersonalText,
    /// The public key of the program.
    pub public_key: Base64,
    /// From.
    pub source: PaymentSource,
    /// The most that one payment may cost.
    pub most: Money,
    /// `daily`, `weekly` or `monthly`.
    pub period: &'static str,
    /// The most in one period.
    pub period_most: Money,
    /// Above it the person decides.
    pub ask_above: Option<Money>,
    /// Who may be paid, sorted.
    pub merchants: Vec<MerchantId>,
    /// The last day.
    pub last_day: CalendarDate,
}

/// What a program has signed for one payment.
#[derive(Clone, PartialEq, Eq)]
pub struct SignedOrder {
    /// The number that the program has given the payment.
    pub order_id: UuidText,
    /// After it the signature is void.
    pub until: Instant,
    /// The signature.
    pub signature: Base64,
}

/// One attempt of an automatic run.
#[derive(Clone, PartialEq, Eq)]
pub struct RunAsk {
    /// The payer.
    pub party_id: String,
    /// The mandate that allows it.
    pub mandate_id: String,
    /// The number of the run under the mandate.
    pub execution: u32,
    /// What is paid.
    pub quote: QuoteAsk,
    /// What the program has signed, where a program pays.
    pub order: Option<SignedOrder>,
}

/// Why a run got no quote.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunRefusal {
    /// Missing funds.
    Unfunded,
    /// A stop order holds the movement back (`TRS-020`).
    Stopped,
    /// Any other refusal.
    Refused,
    /// No usable answer: the same attempt is asked again.
    NoAnswer,
}

/// What `movement.Submit` of a run answered. The movement itself is asked for by its quote.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunSent {
    /// A movement exists.
    Taken,
    /// Refused for missing funds.
    Unfunded,
    /// Refused because of a stop order (`TRS-020`).
    Stopped,
    /// Refused for another reason.
    Refused,
    /// Whether it was taken is not known.
    Unknown,
}

/// `movement`, for mandates and their executions. The same key with the same ask gives the
/// same answer.
pub trait Mandates: Send + Sync {
    /// `movement.PutMandate` with the confirmation that this call of the person carries.
    fn put_mandate<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        terms: &AutoTerms,
    ) -> impl Future<Output = Result<Mandated, Halted>> + Send;
    /// `movement.PutMandate` for a program, with the confirmation that this call carries; the
    /// party of the mandate and the module that owns it.
    fn put_program<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        terms: &ProgramTerms,
    ) -> impl Future<Output = Result<(String, String), Halted>> + Send;
    /// Whether the mandate is in force.
    fn mandate_active(&self, mandate_id: &str) -> impl Future<Output = Answered<bool>> + Send;
    /// `movement.EndMandate`.
    fn end_mandate(&self, mandate_id: &str) -> impl Future<Output = Answered<()>> + Send;
    /// `movement.Quote` of one execution.
    fn quote_run(
        &self,
        key: [u8; 16],
        ask: &RunAsk,
    ) -> impl Future<Output = Result<Quoted, RunRefusal>> + Send;
    /// `movement.Submit` with the mandate as proof.
    fn submit_run(
        &self,
        key: [u8; 16],
        ask: &RunAsk,
        quote_id: &str,
    ) -> impl Future<Output = RunSent> + Send;
}

/// What direct debits need of `party`, `movement` and the network.
pub trait Debits: Send + Sync {
    /// The party that holds this account.
    fn holder(&self, account: &str) -> impl Future<Output = Answered<Option<String>>> + Send;
    /// The available money of the party in this currency, in minor units.
    fn available(&self, party: &str, currency: &str) -> impl Future<Output = Answered<i64>> + Send;
    /// `movement.PutMandate` for a payee, with the confirmation that this call carries.
    fn put_debit_mandate<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        terms: &DebitTerms,
    ) -> impl Future<Output = Result<DebitMandated, Halted>> + Send;
    /// One `network_debit` movement; the same key moves money once.
    fn execute_debit(
        &self,
        key: [u8; 16],
        order: &DebitOrder,
    ) -> impl Future<Output = DebitSent> + Send;
    /// The `return` of an executed debit, complete; its `mov_` ID. The same key returns once.
    fn give_back(
        &self,
        key: [u8; 16],
        movement_id: &str,
        amount: Money,
    ) -> impl Future<Output = Answered<String>> + Send;
    /// Refuses the debit at the network with its code, or the reason word where there is none.
    fn refuse_at_network(
        &self,
        external_ref: &str,
        reason: &str,
        key: [u8; 16],
    ) -> impl Future<Output = Answered<()>> + Send;
}

/// What a customer confirms for a payee.
pub struct DebitTerms {
    /// The ID that the person confirms.
    pub mandate_id: String,
    /// Who confirms.
    pub party_id: String,
    /// The `nte_` reference of the name of the payee.
    pub payee_name_ref: String,
    /// The largest amount of one debit.
    pub most: Money,
    /// `day`, `week`, `month` or `year`: one debit in each.
    pub rhythm: String,
    /// The last day, where there is one.
    pub ends: Option<String>,
}

/// The mandate as `movement` took it.
pub struct DebitMandated {
    /// The ID that the person confirmed.
    pub mandate_id: String,
    /// Whose mandate it is.
    pub party_id: String,
    /// The module that owns it.
    pub owner: String,
}

/// One debit for the books.
pub struct DebitOrder {
    /// The debit, as the structured reference of the movement.
    pub debit_id: String,
    /// Whose account is charged.
    pub party_id: String,
    /// The mandate, in the proof class `mandate`; none in the class `debit`.
    pub mandate_id: Option<String>,
    /// The network's mandate reference.
    pub mandate_ref: String,
    /// What is charged.
    pub amount: Money,
}

/// What became of the submission of a debit.
pub enum DebitSent {
    /// This movement exists.
    Taken(String),
    /// Refused for missing funds.
    Unfunded,
    /// Refused for another reason.
    Refused,
    /// Whether it was taken is not known.
    Unknown,
}

/// What a customer is told about a debit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DebitNews {
    /// A payee asks: confirm the mandate, or it is refused on its day.
    Confirm,
    /// A debit is coming.
    Coming,
    /// The announced sum is above the balance.
    Missing,
    /// Executed, with the ways to block the payee and to take it back.
    Executed,
    /// Refused.
    Refused,
}
