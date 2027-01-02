// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the engine needs from parts that it does not own: the configuration of the institution,
//! the facts of a wallet and the answer of risk and screening.

use std::sync::Arc;

use kit_contract::{Confirmation, Refused};
use kit_db::{Context, DbError, Tx, Work};
use kit_ids::{DeviceId, MandateId, PartyId, WalletId};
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
    /// Amount from which the stronger approval is asked, if any.
    pub approve_plus_from: Option<Money>,
    /// `movement.quoteLifetime` in milliseconds.
    pub quote_lifetime_ms: i64,
    /// `movement.duplicateWindow` in milliseconds.
    pub duplicate_window_ms: i64,
    /// `movement.submitWait` in milliseconds; the bounds of the setting hold in any case.
    pub submit_wait_ms: u64,
    /// `movement.approvalRules` that fit this type and currency (MOV-050).
    pub approvals: Vec<crate::ApprovalRule>,
    /// What the institution has taken from this type (MOV-073).
    pub barred: crate::Barred,
}

/// What an exchange is priced with.
#[derive(Debug, Clone)]
pub struct ExchangeRules {
    /// The margins.
    pub margins: Arc<pricing_limits::CheckedMargins>,
    /// `pricing.rateMaxAge` in milliseconds.
    pub rate_max_age_ms: i64,
}

/// What a module may charge for a service, from the register of the institution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceRules {
    /// The name of who is paid, as the person sees it.
    pub name: String,
    /// Their account or reference, as the person sees it.
    pub account: String,
    /// How long the service may take before the module is asked and staff are told.
    pub lifetime_ms: i64,
    /// In how many captures at most the amount may be booked.
    pub most_captures: u32,
}

/// Gives the rules that count now. Nothing for a type that is switched off.
pub trait Configuration: Send + Sync {
    /// The rules for this type and currency.
    fn rules(&self, movement_type: &str, currency: Currency) -> Option<Rules>;

    /// The day on which money that leaves over this network at `now` is executed, from the
    /// calendar (MOV-006); nothing where it does not answer, and then there is no quote.
    fn execution_day(
        &self,
        network: &str,
        currency: Currency,
        now: kit_ids::Instant,
    ) -> Option<crate::ExecutionDay>;

    /// `movement.submitWait` in milliseconds (MOV-018).
    fn submit_wait_ms(&self) -> u64;

    /// `movement.pendingNoticeAge` in milliseconds (MOV-091), kept within its bounds of ten
    /// seconds to one hour. A program that does not say it has the default of the setting.
    fn pending_notice_ms(&self) -> i64 {
        60_000
    }

    /// The share of an amount that the receiving side leaves to the institution, for a type
    /// whose definition books one; nothing by default, and then the type is off.
    fn discount(&self, _: &str, _: Currency) -> Option<kit_money::Ppm> {
        None
    }

    /// How one currency is changed into another; nothing by default, and then there is no
    /// exchange.
    fn exchange(&self, _: Currency, _: Currency) -> Option<ExchangeRules> {
        None
    }

    /// The most items of one container (`business.maxFileLines`).
    fn container_items(&self) -> u32 {
        10_000
    }

    /// How long a merchant may refund a payment (`merchant.refundPeriod`). Nothing: no refunds.
    fn refund_period_ms(&self, _: Currency) -> Option<i64> {
        None
    }

    /// `transfer.claimLifetime` in milliseconds; nothing by default, and then no money is
    /// sent to a phone number without a wallet.
    fn claim_lifetime(&self, _: Currency) -> Option<i64> {
        None
    }

    /// The payee of a service that this module may charge for; nothing by default, and then
    /// there is no such payment.
    fn service(&self, _: &str, _: &str, _: &str, _: Currency) -> Option<ServiceRules> {
        None
    }

    /// The settings of money sent out for this type and currency; nothing by default.
    fn sending(&self, _: &str, _: Currency) -> Option<crate::SendRules> {
        None
    }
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
    /// The persons who hold it now: its owner and every joint holder.
    pub holders: Vec<PartyId>,
    /// Whether a debit needs the confirmation of every holder (`signing` `all`).
    pub all_sign: bool,
}

/// For whom a person may be asked to decide.
#[derive(Clone, Debug, Default)]
pub struct Asks {
    /// Other persons, each with the rule under which this one decides for them.
    pub owners: Vec<(PartyId, String)>,
    /// The joint wallets that this person holds with others.
    pub wallets: Vec<WalletId>,
}

/// Gives the facts of the wallets of customers. Nothing for any other wallet.
pub trait Directory: Send + Sync {
    /// Asks others, before a transaction, what it needs to know about these wallets.
    fn learn<'a>(
        &'a self,
        _: &'a mut Context,
        _purpose: &'a str,
        _: &'a [WalletId],
    ) -> Work<'a, (), DbError> {
        Box::pin(async { Ok(()) })
    }

    /// The same about persons as agents, whose floats a movement at a counter moves.
    fn learn_agents<'a>(
        &'a self,
        _: &'a mut Context,
        _purpose: &'a str,
        _: &'a [PartyId],
    ) -> Work<'a, (), DbError> {
        Box::pin(async { Ok(()) })
    }

    /// Whose limits count for this float of an agent. Without them no float moves.
    fn agent<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _float: WalletId,
        _agent: PartyId,
    ) -> Work<'t, Option<LimitSide>, DbError> {
        Box::pin(async { Ok(None) })
    }

    /// The facts of this wallet.
    fn wallet<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        wallet: WalletId,
    ) -> Work<'t, Option<WalletFacts>, DbError>;

    /// The facts of many wallets, in this order. A directory that can ask for all at once does.
    fn wallets<'t, 'c: 't>(
        &'t self,
        tx: &'t mut Tx<'c>,
        wallets: &'t [WalletId],
    ) -> Work<'t, Vec<Option<WalletFacts>>, DbError> {
        Box::pin(async move {
            let mut all = Vec::with_capacity(wallets.len());
            for wallet in wallets {
                all.push(self.wallet(tx, *wallet).await?);
            }
            Ok(all)
        })
    }

    /// For whom this person may be asked to decide. Whoever is not named here finds nothing in
    /// the list; [`Directory::may_decide`] still judges each decision.
    fn asks<'t>(&'t self, _: &'t mut Tx<'_>, _person: PartyId) -> Work<'t, Asks, DbError> {
        Box::pin(async { Ok(Asks::default()) })
    }

    /// Whether this person may decide as the second person for that one under the rule, as a
    /// guardian or a chosen trusted person may, or for a company under [`COMPANY`] and
    /// [`COMPANY_ALONE`]. Nobody may unless this says so.
    fn may_decide<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _owner: PartyId,
        _rule: &'t str,
        _person: PartyId,
    ) -> Work<'t, bool, DbError> {
        Box::pin(async { Ok(false) })
    }
}

/// The guard as far as mandates go (`MOV-055`, `MOV-057`).
pub trait MandateGuard: Send + Sync {
    /// Enters a mandate after its own check of the confirmation.
    ///
    /// # Errors
    /// The refusal of the guard, or that it does not answer.
    fn register<'a>(
        &'a self,
        mandate: MandateId,
        confirmation: &'a Confirmation,
    ) -> Work<'a, (), Refused>;

    /// Enters a mandate of a company after its own check of every approver against the rule of
    /// the company. Until it is joined nobody answers.
    ///
    /// # Errors
    /// The refusal of the guard, or that it does not answer.
    fn register_company<'a>(
        &'a self,
        _mandate: MandateId,
        _approvers: &'a [crate::MovementEvidence],
    ) -> Work<'a, (), Refused> {
        Box::pin(async { Err(kit_errors::GeneralError::FeatureDisabled.into()) })
    }

    /// Ends a mandate. Repeating it changes nothing.
    ///
    /// # Errors
    /// That it does not answer.
    fn end(&self, mandate: MandateId) -> Work<'_, (), Refused>;
}

/// The rule under which a person confirms for a company beside others.
pub const COMPANY: &str = "company";
/// The rule under which the confirmation of one person is enough for a company.
pub const COMPANY_ALONE: &str = "company.alone";

/// A person of a company whose confirmation `identity` has checked.
pub struct Confirmer {
    /// Who has confirmed.
    pub party: PartyId,
    /// What they have confirmed, and how strongly.
    pub approved: kit_contract::Approved,
    /// Thumbprint of the key that signed, as the stream of ends names it ([`crate::Gone::Key`]).
    pub key: kit_contract::Hash,
}

/// Has the confirmations of further persons checked (`identity.VerifyApproval`, `MOV-051`). The
/// request layer checks one confirmation of each call; what others have confirmed comes in the
/// request and counts for nothing until this says so.
pub trait Confirmers: Send + Sync {
    /// Passes only if this evidence confirms exactly this content, which the engine has written
    /// itself. A repeat for the same operation gives the same answer.
    ///
    /// # Errors
    /// The refusal of `identity`, or that it does not answer.
    fn check<'a>(
        &'a self,
        evidence: &'a crate::MovementEvidence,
        content: &'a str,
        operation: &'static str,
    ) -> Work<'a, Confirmer, Refused>;
}

/// A sealed PIN with what it confirms. The engine cannot open it, keeps none of it and writes
/// none of it anywhere.
pub struct SealedPin<'a> {
    /// The person whose PIN it is.
    pub party: PartyId,
    /// The phone that sealed it.
    pub device: DeviceId,
    /// Thumbprint of the key of that phone.
    pub phone_key: &'a str,
    /// The envelope, in Base64, sealed to the PIN service.
    pub envelope: &'a str,
    /// The canonical content that the engine has written itself.
    pub content: &'a str,
    /// The canonical object of what the person was shown.
    pub shown: &'a str,
    /// The signature of the phone key over the signed bytes, in Base64 (`PRF-015`).
    pub signature: &'a str,
}

/// Has the PIN service open a sealed PIN. `identity` alone reaches that service, so the program
/// gives this through `identity`.
pub trait PinCheck: Send + Sync {
    /// Passes only if the service has said that the PIN is right.
    ///
    /// # Errors
    /// The refusal of the service, or that it does not answer.
    fn check<'a>(&'a self, sealed: SealedPin<'a>) -> Work<'a, (), Refused>;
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

    /// What the risk side says about the two parties, for the approval rules (MOV-050).
    fn risk_hint<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        source: PartyId,
        destination: PartyId,
    ) -> Work<'t, Option<String>, DbError>;

    /// Judges a payment to an account outside. Nothing passes unless this says so.
    fn screen_payee<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _source: PartyId,
        _account: kit_ids::OutsideAccountId,
        _amount: Money,
    ) -> Work<'t, Screened, DbError> {
        Box::pin(async { Ok(Screened::Missing) })
    }

    /// As [`Screening::screen_movement`], for a payment that a program of the payer has started
    /// (PMT-103). Nothing passes unless this says so.
    fn screen_program<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _movement: kit_ids::MovementId,
        _parties: (PartyId, PartyId),
        _amount: Money,
    ) -> Work<'t, Screened, DbError> {
        Box::pin(async { Ok(Screened::Missing) })
    }

    /// As [`Screening::screen`], for this movement: a repeat asks under the same key.
    fn screen_movement<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        _movement: kit_ids::MovementId,
        parties: (PartyId, PartyId),
        amount: Money,
    ) -> Work<'t, Screened, DbError> {
        self.screen(tx, parties.0, parties.1, amount)
    }
}
