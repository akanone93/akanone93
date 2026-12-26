// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Connected mode (wallets.md §4.2): the bank's wallet system holds the balances. Every change is
//! recorded with its key before the call; a lost answer is unknown and is asked for, never sent
//! under a new key. Movements call [`Connected`] through these ports.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use kit_db::{DbError, Tx, Work};
use kit_flow::Boundaries;
use kit_ids::{Instant, LedgerAccountId, MovementId, WalletId};
use kit_money::Money;
use ledger::LedgerSide;

use crate::Wallets;

mod content;
mod finish;
mod holding;
mod jobs;
mod posting;
mod posting_remote;
mod provider;
mod remote;
mod restricted;
mod steps;
mod transfer;

pub use jobs::{Prolonged, ProviderView};
pub use transfer::{ConnectedReversal, ConnectedTransfer, Progress};

/// An answer that is waited for.
pub type Reply<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// One line of a posting at the provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteLine {
    /// Reference of the wallet at the provider.
    pub wallet_ref: String,
    /// The side.
    pub side: LedgerSide,
    /// The amount, above zero.
    pub amount: Money,
}

/// A change that the provider is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteChange {
    /// `OpenWallet`.
    Open {
        /// The wallet.
        wallet: WalletId,
    },
    /// `PlaceHold`; with `hold_ref` it prolongs that hold.
    Hold {
        /// The wallet at the provider.
        wallet_ref: String,
        /// The amount.
        amount: Money,
        /// Its end.
        expires_at: Instant,
        /// The movement.
        movement: MovementId,
        /// The hold that is prolonged.
        hold_ref: Option<String>,
    },
    /// `ReleaseHold` of all that is left.
    Release {
        /// The hold.
        hold_ref: String,
    },
    /// `CaptureHold`.
    Capture {
        /// The hold.
        hold_ref: String,
        /// The lines.
        lines: Vec<RemoteLine>,
    },
    /// `Post`.
    Post {
        /// The lines.
        lines: Vec<RemoteLine>,
    },
    /// `Reverse`.
    Reverse {
        /// Key of the posting that is taken back.
        posting_key: String,
        /// The lines.
        lines: Vec<RemoteLine>,
    },
}

/// A balance as the provider states it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteBalance {
    /// The wallet at the provider.
    pub wallet_ref: String,
    /// What is booked.
    pub booked: Money,
    /// What can be used.
    pub available: Money,
    /// Time of the state.
    pub as_of: Instant,
    /// The side that the provider blocks, if it states one.
    pub blocked: Option<crate::WalletRestrictionSide>,
    /// Its signed statement that it has lifted its restrictions.
    pub lifted: Option<Vec<u8>>,
}

/// What the provider answers to a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteAnswer {
    /// Carried out.
    Done {
        /// Reference of the wallet, hold or posting.
        reference: String,
        /// When.
        booked_at: Instant,
        /// The signed statement `hold`, for a hold.
        statement: Option<Vec<u8>>,
        /// The balances after it.
        balances: Vec<RemoteBalance>,
    },
    /// Refused; nothing was changed.
    Refused,
}

/// What `GetPosting` says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Enquiry {
    /// Certainly nothing was carried out.
    NotKnown,
    /// The answer of the request with this key.
    Answered(RemoteAnswer),
}

/// What a genuine statement `hold` names (proofs §8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatedHold {
    /// The account.
    pub wallet_ref: String,
    /// The movement.
    pub movement: MovementId,
    /// Amount and currency.
    pub amount: Money,
    /// Its end.
    pub until: Instant,
}

/// The connector of the type `wallet_provider`. Nothing means that no answer came.
pub trait BankSystem: Send + Sync {
    /// `GetBalance`.
    fn balance<'a>(&'a self, wallet_ref: &'a str) -> Reply<'a, Option<RemoteBalance>>;
    /// A change under this key.
    fn send<'a>(
        &'a self,
        key: &'a str,
        change: &'a RemoteChange,
    ) -> Reply<'a, Option<RemoteAnswer>>;
    /// `GetPosting`.
    fn posting<'a>(&'a self, key: &'a str) -> Reply<'a, Option<Enquiry>>;
    /// The wallet and time that a genuine statement of a lifted restriction names.
    fn lifting(&self, bytes: &[u8]) -> Option<(String, Instant)>;
    /// The content of a statement, only if its signature is that of the connector.
    fn statement(&self, bytes: &[u8]) -> Option<StatedHold>;
}

/// The instruction of the exit `wallet` (guard §4.9): one paying and one receiving wallet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExitInstruction {
    /// The movement.
    pub movement: MovementId,
    /// The step of the movement.
    pub step: i32,
    /// The paying wallet at the provider.
    pub from: String,
    /// The receiving wallet at the provider.
    pub to: String,
    /// The amount.
    pub amount: Money,
}

/// What the guard says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitPermit {
    /// The hash of the permit.
    Given([u8; 32]),
    /// Refused.
    Refused,
    /// No answer.
    Unknown,
}

/// Instruction and permit of the exit `wallet`. A repeat for the same step gives the same.
pub trait WalletExit: Send + Sync {
    /// Asks for a permit.
    fn permit<'a>(&'a self, instruction: &'a ExitInstruction) -> Reply<'a, ExitPermit>;
}

/// What the module that placed a movement does for it.
pub trait MovementOwner: Send + Sync {
    /// The payment to another system, covered by the hold; the same movement pays once.
    /// Nothing means that the outcome is unknown.
    fn pay_outside(&self, movement: MovementId) -> Reply<'_, Option<bool>>;
    /// Staff must look: a refusal after money moved, or an unproven hold. Opens one exception
    /// for a movement and reason.
    fn exception<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        movement: MovementId,
        reason: &'static str,
    ) -> Work<'t, (), DbError>;
    /// The hold will end and could not be prolonged (`WAL-026`): no money may leave.
    fn hold_ends<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        movement: MovementId,
        ends_at: Instant,
    ) -> Work<'t, (), DbError>;
    /// The changes of the caller that become final with the completion (`commit_with`).
    fn completed<'t>(&'t self, tx: &'t mut Tx<'_>, movement: MovementId) -> Work<'t, (), DbError>;
}

/// Where connected mode books and what it asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectedAccounts {
    /// The collecting wallet of the institution at the provider.
    pub collecting_ref: String,
    /// The mirror account of the wallets, with the policy `unbounded`.
    pub mirror: LedgerAccountId,
    /// The account `2900`.
    pub unsettled: LedgerAccountId,
}

/// Wallets in connected mode.
#[derive(Clone)]
pub struct Connected {
    pub(crate) wallets: Wallets,
    pub(crate) bank: Arc<dyn BankSystem>,
    pub(crate) exit: Arc<dyn WalletExit>,
    pub(crate) owner: Arc<dyn MovementOwner>,
    pub(crate) accounts: ConnectedAccounts,
    pub(crate) boundaries: Boundaries,
}

impl Connected {
    /// Wallets whose balances stand in the bank's system.
    #[must_use]
    pub fn new(
        wallets: Wallets,
        bank: Arc<dyn BankSystem>,
        exit: Arc<dyn WalletExit>,
        owner: Arc<dyn MovementOwner>,
        accounts: ConnectedAccounts,
    ) -> Self {
        Self {
            wallets,
            bank,
            exit,
            owner,
            accounts,
            boundaries: Boundaries::default(),
        }
    }

    /// The same with the register of step boundaries.
    #[must_use]
    pub fn with_boundaries(mut self, boundaries: Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }
}
