// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from others: `wallets`, `movement`, `parties`, `configuration`, the
//! savings provider and the worker. An answer that does not come is [`Unanswered`], never a yes.

use core::future::Future;

use jiff::civil::Date;
use kit_ids::{
    Masked, MovementId, PartyId, PrivateTextId, QuoteId, SavingsGroupId, SavingsId, WalletId,
};
use kit_money::{Currency, Money};

use crate::insurer::{
    Cancellation, ClaimFacts, ClaimSent, Cover, HoldingTransaction, InsuranceProduct, Offer,
};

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
    /// `group_contribution`.
    GroupContribution,
    /// `group_payout`.
    GroupPayout,
    /// `partner_payment`: a premium.
    PartnerPayment,
    /// `partner_payout`: money of an insurer for the holder.
    PartnerPayout,
}

/// What a movement of a group carries: the member it concerns, and for a payout the approval
/// of each person, all over the same request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupPart {
    /// The group.
    pub group: SavingsGroupId,
    /// The member who pays or receives.
    pub member: PartyId,
    /// The request that is paid; none for a contribution.
    pub request: Option<String>,
    /// Who approved it, with the ID of each approval.
    pub approvals: Vec<(PartyId, String)>,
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
    /// The goal, deposit or policy that it concerns; for a group, the group.
    pub object: SavingsId,
    /// The group part of a movement of a group.
    pub group: Option<GroupPart>,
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
    /// Refused because of a stop order: no money has moved (`TRS-020`).
    Stopped,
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
    /// The goal that receives, or the policy whose premium it pays.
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

/// One instrument that the provider holds for a person.
#[derive(Clone, Debug)]
pub struct Holding {
    /// The provider.
    pub provider: String,
    /// The instrument.
    pub instrument: String,
    /// The quantity, as a decimal number.
    pub quantity: String,
    /// The value.
    pub value: Money,
    /// The day of the value.
    pub value_date: Date,
    /// Where the value comes from.
    pub source: String,
    /// Documents, by their UUIDs.
    pub documents: Vec<String>,
}

/// The settings of groups (§9).
#[derive(Clone, Copy, Debug)]
pub struct GroupSettings {
    /// `savings.groupMaxMembers`.
    pub max_members: u32,
    /// `savings.groupFormingLifetime` in days.
    pub forming_days: u32,
    /// `savings.invitationLifetime` in days.
    pub invitation_days: u32,
    /// `savings.payoutApprovalLifetime` in hours.
    pub approval_hours: u32,
    /// `savings.newOfficerWaiting` in days.
    pub officer_waiting_days: u32,
    /// `savings.groupBalanceMax` in minor units.
    pub balance_max: i64,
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
    /// `savings.holdingMaxAge` in days.
    pub holding_max_age_days: u32,
    /// The code of the statement that the institution only arranges insurance.
    pub arranger_code: String,
    /// The code of the way to complain about insurance.
    pub complaint_code: String,
    /// `savings.claimEnquiryInterval` in hours.
    pub claim_enquiry_hours: u32,
    /// The settings of groups.
    pub groups: GroupSettings,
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
    /// The PDF certificate of the part `worker`, once for each deposit, from this content (JSON),
    /// the name of the owner and [`crate::forms::CERTIFICATE`].
    fn certificate(
        &self,
        deposit: SavingsId,
        owner: PartyId,
        content: &str,
    ) -> impl Future<Output = Answer<[u8; 16]>> + Send;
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
    /// `party.CheckRight`: whether this person may act now; `false` for one who is
    /// restricted, closed or not accepted.
    fn may_take_part(&self, party: PartyId) -> impl Future<Output = Answer<bool>> + Send;
    /// `wallet.Open` of the group wallet, the group ID as key.
    fn open_group_wallet(
        &self,
        group: SavingsGroupId,
        currency: Currency,
    ) -> impl Future<Output = Answer<WalletId>> + Send;
    /// `party.GetMasked`: one entry for each party, in their order.
    fn masked_names(
        &self,
        parties: &[PartyId],
    ) -> impl Future<Output = Answer<Vec<Option<Masked>>>> + Send;
    /// The wallet for daily use that receives for this person; none where there is none.
    fn own_wallet(
        &self,
        party: PartyId,
        currency: Currency,
    ) -> impl Future<Output = Answer<Option<WalletId>>> + Send;
    /// Whether this private text belongs to this party.
    fn owns_text(
        &self,
        party: PartyId,
        text: PrivateTextId,
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// `investments.ListHoldings` of the provider, for this party alone.
    fn holdings(&self, party: PartyId) -> impl Future<Output = Answer<Vec<Holding>>> + Send;
    /// `investments.ListTransactions` of the provider, for this party alone, newest first.
    fn holding_transactions(
        &self,
        party: PartyId,
    ) -> impl Future<Output = Answer<Vec<HoldingTransaction>>> + Send;
    /// Whether this document belongs to this party.
    fn owns_document(
        &self,
        party: PartyId,
        document: &str,
    ) -> impl Future<Output = Answer<bool>> + Send;
    /// `insurance.ListProducts`.
    fn insurance_products(&self) -> impl Future<Output = Answer<Vec<InsuranceProduct>>> + Send;
    /// `insurance.GetQuote`; none where the insurer offers no cover.
    fn insurance_quote(
        &self,
        insurer: &str,
        product: &str,
        insured: PartyId,
        answers: Option<PrivateTextId>,
    ) -> impl Future<Output = Answer<Option<Offer>>> + Send;
    /// `insurance.BuyPolicy`, the policy ID as unique key.
    fn insurance_buy(
        &self,
        policy: SavingsId,
        quote: &str,
        insured: PartyId,
    ) -> impl Future<Output = Answer<Cover>> + Send;
    /// `insurance.GetPolicy`.
    fn insurance_get(&self, policy: SavingsId) -> impl Future<Output = Answer<Cover>> + Send;
    /// `insurance.ReportPremium`, once for its key.
    fn insurance_premium(
        &self,
        policy: SavingsId,
        due: Date,
        amount: Money,
        key: &str,
    ) -> impl Future<Output = Answer<Cover>> + Send;
    /// `insurance.CancelPolicy`, the same answer for every repeat.
    fn insurance_cancel(
        &self,
        policy: SavingsId,
        on: Date,
    ) -> impl Future<Output = Answer<Cancellation>> + Send;
    /// `insurance.FileClaim`, the claim ID as unique key.
    fn insurance_file(&self, claim: &ClaimSent) -> impl Future<Output = Answer<()>> + Send;
    /// `insurance.FileClaim` with the action `add`, once for its answers.
    fn insurance_add(&self, claim: &ClaimSent) -> impl Future<Output = Answer<()>> + Send;
    /// `insurance.GetClaim`.
    fn insurance_claim(&self, claim: &str) -> impl Future<Output = Answer<ClaimFacts>> + Send;
    /// Whether the PIN opened the private pages of the live USSD session of this person
    /// (`IDN-111`). Until it is joined nobody answers.
    fn private_pages(&self, _party: PartyId) -> impl Future<Output = Answer<bool>> + Send {
        core::future::ready(Err(Unanswered))
    }
    /// Whether `identity` verified the PIN of this approval, for this content alone, in a
    /// live USSD session of this person. Until it is joined nobody answers.
    fn ussd_pin(
        &self,
        _party: PartyId,
        _approval: kit_ids::ApprovalId,
        _content: &str,
    ) -> impl Future<Output = Answer<bool>> + Send {
        core::future::ready(Err(Unanswered))
    }
}
