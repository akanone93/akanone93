// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What schedules need of `movement` and of the configuration. Money moves only through a
//! quote and a submission of `movement` under a mandate; nothing that comes back is taken on
//! trust.

use core::future::Future;

use kit_contract::{Admitted, Halted};
use kit_money::Money;

use crate::ports::{Answered, Endpoint};
use crate::{TransferFrequency, op};

/// The terms of a mandate, for `movement.PutMandate`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MandateTerms {
    /// The wallet or the saved account outside that receives.
    pub destination: Endpoint,
    /// The most that one run may send.
    pub most: Money,
    /// The rhythm.
    pub rhythm: TransferFrequency,
    /// The number of runs, where the end is a number.
    pub executions: Option<u32>,
    /// The last day, where the end is a date.
    pub last_day: Option<String>,
}

/// What `movement.PutMandate` answered.
#[derive(Clone, Debug)]
pub struct Mandated {
    /// The ID that the person confirmed.
    pub mandate_id: String,
    /// Whose mandate it is.
    pub party_id: String,
    /// The module that owns it.
    pub owner: String,
    /// Whether it is `active`; otherwise it waits.
    pub active: bool,
    /// The terms as `movement` holds them: those that the person confirmed.
    pub terms: MandateTerms,
}

/// What a mandate is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MandateStanding {
    /// Not entered by the guard yet.
    Waiting,
    /// In force.
    Active,
    /// Ended or replaced.
    Ended,
}

/// One attempt of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunAsk {
    /// The payer.
    pub party_id: String,
    /// The mandate.
    pub mandate_id: String,
    /// The number of the run.
    pub execution: u32,
    /// From.
    pub source: Endpoint,
    /// To.
    pub destination: Endpoint,
    /// What is sent.
    pub amount: Money,
    /// `p2p_transfer` to a wallet; `instant_out` or `bank_transfer_out` to an account outside.
    pub movement_type: String,
}

/// The quote of an attempt.
#[derive(Clone, Debug)]
pub struct RunQuote {
    /// `qte_` ID.
    pub quote_id: String,
    /// The ask as `movement` understood it.
    pub ask: RunAsk,
}

/// What stands for a quote of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// The movement completed.
    Completed(String),
    /// The movement is pending, held or of unknown outcome.
    Open(String),
    /// Refused for missing funds.
    Unfunded,
    /// Refused or failed otherwise.
    Refused,
}

/// `movement`, for mandates. The same key with the same ask gives the same answer.
pub trait Mandates: Send + Sync {
    /// `movement.PutMandate` with the confirmation that this call of the person carries.
    fn put_mandate(
        &self,
        admitted: &Admitted<op::CreateSchedule>,
        terms: &MandateTerms,
    ) -> impl Future<Output = Result<Mandated, Halted>> + Send;
    /// The same for changed terms, which end the former mandate.
    fn replace_mandate(
        &self,
        admitted: &Admitted<op::ChangeSchedule>,
        terms: &MandateTerms,
        former: &str,
    ) -> impl Future<Output = Result<Mandated, Halted>> + Send;
    /// What the mandate is now.
    fn mandate(&self, mandate: &str) -> impl Future<Output = Answered<MandateStanding>> + Send;
    /// `movement.EndMandate`.
    fn end_mandate(&self, mandate: &str) -> impl Future<Output = Answered<()>> + Send;
    /// `movement.Quote` of one execution.
    fn quote_run(
        &self,
        key: [u8; 16],
        ask: &RunAsk,
    ) -> impl Future<Output = Result<RunQuote, Result<Standing, Halted>>> + Send;
    /// `movement.Submit` with the mandate as proof.
    fn submit_run(
        &self,
        key: [u8; 16],
        ask: &RunAsk,
        quote: &str,
    ) -> impl Future<Output = Result<Standing, Halted>> + Send;
    /// The movement of this quote; nothing where there is none.
    fn run_standing(&self, quote: &str) -> impl Future<Output = Answered<Option<Standing>>> + Send;
}

/// Now, in the time zone of the institution.
#[derive(Clone, Debug)]
pub struct LocalNow {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// Minutes after midnight of the local clock.
    pub minute: u32,
}

/// The time zone and `config.calendar`.
pub trait Calendar: Send + Sync {
    /// The local date and time now.
    fn local_now(&self) -> LocalNow;
    /// The days that are no business days within 31 days of any of these dates.
    fn closed_days(&self, near: &[&str]) -> Vec<String>;
}
