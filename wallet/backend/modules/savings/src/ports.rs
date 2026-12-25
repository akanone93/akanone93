// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from others: `wallets`, `movement`, `parties`, `configuration`, the
//! savings provider and the worker. An answer that does not come is [`Unanswered`], never a yes.

use core::future::Future;

use jiff::civil::Date;
use kit_ids::{MovementId, PartyId, QuoteId, SavingsId, WalletId};
use kit_money::{Currency, Money};

/// No clear answer came: nobody knows whether it was carried out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unanswered;

/// The answer of a port.
pub type Answer<T> = Result<T, Unanswered>;

/// What kind of wallet one is, as far as savings cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalletRole {
    /// A wallet of a customer for daily use.
    Own,
    /// The pot of a goal.
    Pot,
    /// Every other wallet.
    Other,
}

/// What savings knows of a wallet.
#[derive(Clone, Copy, Debug)]
pub struct WalletFacts {
    /// The party that owns it.
    pub owner: PartyId,
    /// Its kind.
    pub role: WalletRole,
    /// Its currency.
    pub currency: Currency,
    /// The booked balance.
    pub booked: Money,
    /// What can be taken out now.
    pub available: Money,
    /// Whether money can be credited.
    pub can_receive: bool,
}

/// The movement types that savings asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveKind {
    /// `savings_contribution`.
    Contribution,
    /// `savings_withdrawal`.
    Withdrawal,
    /// `deposit_open`.
    DepositOpen,
    /// `deposit_close`.
    DepositClose,
    /// `interest`.
    Interest,
}

/// One movement that savings asks `movement` to make. The key is the same for every repeat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    /// Stable key of this movement.
    pub key: String,
    /// The movement type.
    pub kind: MoveKind,
    /// The wallet that pays; none where an account of savings or the institution pays.
    pub from: Option<WalletId>,
    /// The wallet that receives.
    pub to: Option<WalletId>,
    /// The goal or deposit that it concerns.
    pub object: SavingsId,
    /// The amount without interest.
    pub amount: Money,
    /// Gross interest paid with it.
    pub interest: Money,
    /// Tax kept back from the interest.
    pub tax: Money,
}

/// How a movement ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    /// Completed, with its ID.
    Done(MovementId),
    /// Refused, failed, cancelled or expired: no money has moved.
    Refused,
}

/// A standing approval handed to `movement.PutMandate`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mandate {
    /// Its ID, the same for every repeat.
    pub id: [u8; 16],
    /// Who has approved it.
    pub party: PartyId,
    /// The wallet that pays.
    pub source: WalletId,
    /// The goal that receives.
    pub goal: SavingsId,
    /// The most that one run may move.
    pub most: Money,
}

/// What the savings provider says about a deposit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderState {
    /// It has never heard of this deposit.
    Absent,
    /// The deposit is open.
    Open,
    /// The deposit is closed.
    Closed,
    /// It refuses the deposit.
    Refused,
}

/// The settings of the module (§9) as they stand now.
#[derive(Clone, Debug)]
pub struct Settings {
    /// `savings.maxGoals`.
    pub max_goals: u32,
    /// `savings.ruleFailureLimit`.
    pub rule_failure_limit: u32,
    /// `savings.emergencyExitDelay` in hours.
    pub exit_delay_hours: u32,
    /// `savings.forecastWindow` in days.
    pub forecast_window_days: u32,
    /// `savings.mode` is `connected`.
    pub connected: bool,
    /// `products.coolingOffDays`.
    pub cooling_off_days: u32,
    /// `savings.rateNotice` in days.
    pub rate_notice_days: u32,
    /// `savings.terms`: every version of every product.
    pub terms: Vec<crate::ProductTerms>,
}

impl Settings {
    /// The terms of a product that hold on a date: the latest version that has started.
    #[must_use]
    pub fn current(&self, product: &str, date: Date) -> Option<&crate::ProductTerms> {
        self.terms
            .iter()
            .filter(|t| t.product == product && t.from <= date)
            .max_by_key(|t| t.version)
            .filter(|t| t.until.is_none_or(|until| date < until) && t.is_valid())
    }
}

/// Everything outside the own database. Every change takes a key or an ID of the caller, so a
/// repeat has no second effect.
pub trait Outside: Send + Sync {
    /// The settings.
    fn settings(&self) -> Settings;
    /// The present business date.
    fn today(&self) -> Date;
    /// Whether the institution works on this date.
    fn business_day(&self, date: Date) -> bool;
    /// One wallet; none where there is none.
    fn wallet(&self, id: WalletId) -> impl Future<Output = Answer<Option<WalletFacts>>> + Send;
    /// The closing booked balance of a wallet on a closed business date, of `ledger`.
    fn closing_balance(
        &self,
        wallet: WalletId,
        date: Date,
    ) -> impl Future<Output = Answer<Money>> + Send;
    /// Has `movement` reserve the amount of this transfer (`service_step`), once for its key;
    /// `false` where it refuses.
    fn reserve(&self, transfer: &Transfer) -> impl Future<Output = Answer<bool>> + Send;
    /// Ends the reservation of this key.
    fn release(&self, key: &str) -> impl Future<Output = Answer<()>> + Send;
    /// `savings_provider.OpenDeposit`, the deposit ID as unique key.
    fn provider_open(
        &self,
        deposit: SavingsId,
        amount: Money,
    ) -> impl Future<Output = Answer<ProviderState>> + Send;
    /// `savings_provider.GetDeposit`.
    fn provider_get(
        &self,
        deposit: SavingsId,
    ) -> impl Future<Output = Answer<ProviderState>> + Send;
    /// `savings_provider.CloseDeposit`, once for its key.
    fn provider_close(
        &self,
        deposit: SavingsId,
        amount: Money,
        key: &str,
    ) -> impl Future<Output = Answer<ProviderState>> + Send;
    /// The PDF certificate of the part `worker`, once for each deposit.
    fn certificate(&self, deposit: SavingsId) -> impl Future<Output = Answer<[u8; 16]>> + Send;
    /// Puts a matured deposit that cannot be paid on the list of staff, once.
    fn tell_staff(&self, deposit: SavingsId) -> impl Future<Output = Answer<()>> + Send;
    /// `wallet.Open` of kind `pot` for this goal, the goal ID as key.
    fn open_pot(
        &self,
        goal: SavingsId,
        owner: PartyId,
        currency: Currency,
    ) -> impl Future<Output = Answer<WalletId>> + Send;
    /// `wallet.Close`; `false` where the wallet is not empty.
    fn close_pot(&self, pot: WalletId) -> impl Future<Output = Answer<bool>> + Send;
    /// `party.CheckRight`: whether the actor may act as guardian of the holder.
    fn may_act(&self, actor: PartyId, holder: PartyId)
    -> impl Future<Output = Answer<bool>> + Send;
    /// `movement.Prepare`; none where `movement` refuses.
    fn quote(&self, transfer: &Transfer) -> impl Future<Output = Answer<Option<QuoteId>>> + Send;
    /// The end of the movement with this key; none where none was ever submitted.
    fn outcome(&self, key: &str) -> impl Future<Output = Answer<Option<Moved>>> + Send;
    /// Submits a movement of the module.
    fn submit(&self, transfer: &Transfer) -> impl Future<Output = Answer<Moved>> + Send;
    /// `movement.PutMandate`; `false` where it is refused.
    fn put_mandate(&self, mandate: &Mandate) -> impl Future<Output = Answer<bool>> + Send;
    /// `movement.EndMandate`.
    fn end_mandate(&self, id: [u8; 16]) -> impl Future<Output = Answer<()>> + Send;
}
