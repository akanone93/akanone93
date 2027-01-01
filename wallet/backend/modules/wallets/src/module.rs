// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module, its settings and why it does not do something.

use std::sync::Arc;

use kit_db::{DbError, RowId, Tx, Work};
use kit_errors::GeneralError;
use kit_flow::Boundaries;
use kit_ids::{Clock, LedgerAccountId, Random};
use kit_money::{Currency, Money};
use ledger::Ledger;

use crate::dormancy::NoIdentities;
use crate::endings::NoUses;
use crate::levels::NoLevels;
use crate::queries::Find;
use crate::safeguarding::{NoAlarm, NoBanks};
use crate::{Alarm, Banks, Identities, Levels, Stops, Uses, WalletError, WalletEvent};

/// The settings of wallets.md §9 that the built operations use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `wallet.maxPerParty`.
    pub max_per_party: u8,
    /// `wallet.pendingMax`, in seconds.
    pub pending_max_seconds: u32,
    /// `wallet.restrictionReview`, in days.
    pub review_days: u16,
    /// Digits of a number in the form `own`, 10 to 16.
    pub number_digits: u8,
    /// The currencies in which wallets are offered.
    pub currencies: Vec<Currency>,
    /// `wallet.minimumBalance`, one amount for each currency that has one above zero.
    pub minimum: Vec<Money>,
    /// `wallet.protectedAmount`, the same way.
    pub protected: Vec<Money>,
    /// The most shares that one estate may name.
    pub estate_shares: u16,
    /// `wallet.jointOnDeath` is `survivor`; else `block`.
    pub joint_survivor: bool,
    /// `wallet.dormantAfter`, in months, 3 to 36.
    pub dormant_after_months: u8,
    /// `wallet.dormancyNotice`: days before, each 1 to 180, at most five.
    pub dormancy_notice_days: Vec<u8>,
    /// `wallet.safeguardAccounts`: the accounts of the safeguarded bank accounts.
    pub safeguard_accounts: Vec<(Currency, LedgerAccountId)>,
    /// The code of the bank of each safeguarded account.
    pub safeguard_banks: Vec<(LedgerAccountId, String)>,
    /// `safeguarding.bankShareMax` of the country pack, in percent; nothing is no limit.
    pub bank_share_max: Option<u8>,
    /// `wallet.safeguardCounting`.
    pub safeguard_counting: Counting,
    /// `wallet.safeguardTolerance` in parts per million of the required money, 0 to 10.
    pub safeguard_tolerance_ppm: u8,
    /// `wallet.safeguardInterest`: the part of customers and authority, in parts per million.
    pub safeguard_interest_ppm: u32,
    /// `wallet.unclaimedAfter`, in years, 1 to 30.
    pub unclaimed_after_years: u8,
    /// `wallet.handOver`; nothing is off.
    pub hand_over: Option<HandOver>,
}

/// `wallet.handOver`: what goes to the authority.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandOver {
    /// The smallest amount, for each currency that has one.
    pub smallest: Vec<Money>,
    /// How long an item is kept before it may be handed over, in days.
    pub wait_days: u16,
}

/// `wallet.safeguardCounting`: up to which age, 0 to 5 days, money that others owe counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counting {
    /// Account `1100`.
    pub networks: u8,
    /// Account `1110`.
    pub cards: u8,
    /// Account `1120`.
    pub billers: u8,
    /// Account `1200`.
    pub transit: u8,
}

impl Settings {
    /// The defaults of the document for these currencies.
    #[must_use]
    pub fn new(currencies: Vec<Currency>) -> Self {
        Self {
            max_per_party: 5,
            pending_max_seconds: 72 * 3600,
            review_days: 90,
            number_digits: 12,
            currencies,
            minimum: Vec::new(),
            protected: Vec::new(),
            estate_shares: 50,
            joint_survivor: false,
            dormant_after_months: 12,
            dormancy_notice_days: vec![60, 30, 7],
            safeguard_accounts: Vec::new(),
            safeguard_banks: Vec::new(),
            bank_share_max: None,
            safeguard_counting: Counting {
                networks: 2,
                cards: 3,
                billers: 2,
                transit: 1,
            },
            safeguard_tolerance_ppm: 0,
            safeguard_interest_ppm: 0,
            unclaimed_after_years: 5,
            hand_over: None,
        }
    }
}

/// Why wallets did not do what was asked. A transaction that met a fault of the database is
/// not completed.
#[derive(Debug, thiserror::Error)]
pub enum Fault {
    /// Wallets refuse, with a code of their own.
    #[error("{0}")]
    Refused(#[from] WalletError),
    /// The ledger did not do it.
    #[error("{0}")]
    Ledger(#[from] ledger::Fault),
    /// The request is refused with a general code.
    #[error("{0}")]
    General(GeneralError),
    /// The database did not do the work.
    #[error("the database did not do the work")]
    Database(#[from] DbError),
    /// A stored value does not have the form that this program writes.
    #[error("the stored value {0} does not have its form")]
    Damaged(&'static str),
}

impl Fault {
    pub(crate) const fn invalid(field: &'static str) -> Self {
        Self::General(GeneralError::InvalidRequest { field })
    }

    pub(crate) const fn not_found() -> Self {
        Self::General(GeneralError::NotFound)
    }
}

/// A wallet as it stands in the database.
pub(crate) struct Row {
    pub(crate) id: RowId,
    pub(crate) kind: String,
    pub(crate) purpose: String,
    pub(crate) owner: String,
    pub(crate) currency: String,
    pub(crate) number: String,
    pub(crate) account: RowId,
}

/// Writes an event of the module into the transaction of its change.
pub trait Outbox: Send + Sync {
    /// Stores the event about the wallet.
    fn write<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        wallet: String,
        event: WalletEvent,
    ) -> Work<'t, (), DbError>;
}

/// The wallets. It keeps nothing in memory.
#[derive(Clone)]
pub struct Wallets {
    pub(crate) ledger: Ledger,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) settings: Arc<Settings>,
    outbox: Arc<dyn Outbox>,
    pub(crate) stops: Arc<dyn Stops>,
    pub(crate) uses: Arc<dyn Uses>,
    pub(crate) identities: Arc<dyn Identities>,
    pub(crate) banks: Arc<dyn Banks>,
    pub(crate) alarm: Arc<dyn Alarm>,
    pub(crate) levels: Arc<dyn Levels>,
    pub(crate) boundaries: Boundaries,
}

impl Wallets {
    /// Hands the module boundaries that tell a test of each step (`VER-050`).
    #[must_use]
    pub fn watched_by(mut self, boundaries: Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }

    /// Wallets whose balances stand in this ledger (`native` mode).
    #[must_use]
    pub fn new(
        ledger: Ledger,
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        settings: Arc<Settings>,
        outbox: Arc<dyn Outbox>,
        stops: Arc<dyn Stops>,
    ) -> Self {
        Self {
            ledger,
            clock,
            random,
            settings,
            outbox,
            stops,
            uses: Arc::new(NoUses),
            identities: Arc::new(NoIdentities),
            banks: Arc::new(NoBanks),
            alarm: Arc::new(NoAlarm),
            levels: Arc::new(NoLevels),
            boundaries: Boundaries::default(),
        }
    }

    /// The same wallets that ask here whether an identity is still valid.
    #[must_use]
    pub fn with_identities(mut self, identities: Arc<dyn Identities>) -> Self {
        self.identities = identities;
        self
    }

    /// The same wallets that ask here for the level of the cell. Until they can, every
    /// opening, lifting, reactivating and closing is refused (`WAL-090`).
    #[must_use]
    pub fn with_levels(mut self, levels: Arc<dyn Levels>) -> Self {
        self.levels = levels;
        self
    }

    /// The same wallets that ask these modules before they close a wallet.
    #[must_use]
    pub fn with_uses(mut self, uses: Arc<dyn Uses>) -> Self {
        self.uses = uses;
        self
    }

    /// The same wallets that ask these banks for present balances.
    #[must_use]
    pub fn with_banks(mut self, banks: Arc<dyn Banks>) -> Self {
        self.banks = banks;
        self
    }

    /// The same wallets that send the alert of the highest level here.
    #[must_use]
    pub fn with_alarm(mut self, alarm: Arc<dyn Alarm>) -> Self {
        self.alarm = alarm;
        self
    }

    pub(crate) async fn find(&self, tx: &mut Tx<'_>, id: RowId) -> Result<Row, Fault> {
        let found = tx.optional::<Find>((&[id],)).await?;
        let Some((id, kind, purpose, owner, currency, number, _, _, account)) = found else {
            return Err(Fault::not_found());
        };
        let account = account.ok_or(Fault::Damaged("account"))?;
        Ok(Row {
            id,
            kind,
            purpose,
            owner,
            currency,
            number,
            account,
        })
    }

    pub(crate) async fn tell(
        &self,
        tx: &mut Tx<'_>,
        subject: impl std::fmt::Display,
        event: WalletEvent,
    ) -> Result<(), Fault> {
        self.outbox.write(tx, subject.to_string(), event).await?;
        Ok(())
    }
}
