// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from others. The composing program answers these from `wallets`,
//! `movement`, `connectors`, `fx_rates` and `configuration`; a source that does not answer
//! gives [`SourceDown`], never an empty or zero value.

use core::future::{Future, poll_fn};
use core::pin::Pin;
use core::task::Poll;
use core::time::Duration;

use kit_contract::{Code, EntityRef, Language};
use kit_ids::{Instant, MovementId, MovementReference, PartyId};
use kit_money::{Currency, Money, Rate};

use crate::{AccountDirection, AccountEntryState, AccountFormat, AccountKind};

/// The source could not be read. It says nothing about the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceDown;

/// The answer of a source, when it comes.
pub type Asking<'a, T> = Pin<Box<dyn Future<Output = Result<T, SourceDown>> + Send + 'a>>;

/// A thing that a source knows: its kind and the core reference or the ID of the thing.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    /// Kind of the thing.
    pub kind: AccountKind,
    /// Core reference of a bank account, otherwise the ID. Never logged.
    pub reference: &'a str,
}

/// An active hold.
#[derive(Clone, Debug)]
pub struct Hold {
    /// Amount held.
    pub amount: Money,
    /// Why.
    pub reason: Code,
    /// When it ends.
    pub ends_at: Option<Instant>,
}

/// A balance as its source gave it.
#[derive(Clone, Debug)]
pub struct Reading {
    /// What can be spent.
    pub available: Money,
    /// What is booked.
    pub booked: Money,
    /// The time of the source.
    pub as_of: Instant,
    /// Active holds.
    pub holds: Vec<Hold>,
}

/// An account that the core reports for the bank customer proven for a party.
#[derive(Clone)]
pub struct CoreAccount {
    /// Reference of the core. Secret.
    pub reference: String,
    /// The account number. Never logged.
    pub number: String,
    /// Currency of the account.
    pub currency: Currency,
    /// Not closed.
    pub open: bool,
}

/// One movement or core entry of a thing.
#[derive(Clone)]
pub struct Item {
    /// Ledger line or core entry reference, unique for the thing.
    pub source_ref: String,
    /// The movement, where there is one.
    pub movement_id: Option<MovementId>,
    /// Network reference, where there is one.
    pub network_ref: Option<String>,
    /// In or out.
    pub direction: AccountDirection,
    /// Amount.
    pub amount: Money,
    /// Fee.
    pub fee: Option<Money>,
    /// Tax.
    pub tax: Option<Money>,
    /// State.
    pub state: AccountEntryState,
    /// Movement type.
    pub r#type: Code,
    /// The other side.
    pub counterparty_ref: Option<EntityRef>,
    /// Its name, for search. Never logged.
    pub payee_name: Option<String>,
    /// Merchant category.
    pub merchant_category: Option<Code>,
    /// Kind of biller.
    pub biller_kind: Option<Code>,
    /// Label.
    pub label_key: Option<Code>,
    /// Booking time.
    pub booked_at: Option<Instant>,
    /// Time of creation.
    pub created_at: Instant,
}

/// What a source knows of one thing.
pub struct History {
    /// The items.
    pub items: Vec<Item>,
    /// The time up to which they are complete.
    pub complete_to: Instant,
}

/// A movement as `movement` shows it now.
#[derive(Clone)]
pub struct Movement {
    /// Which movement this is. An answer for another one is refused.
    pub id: MovementId,
    /// Present state.
    pub state: AccountEntryState,
    /// Reference for people.
    pub reference: MovementReference,
    /// States reached, with their time.
    pub timeline: Vec<(Code, Instant)>,
    /// The other movement of a returned or reversed payment.
    pub related: Option<MovementId>,
    /// Amount.
    pub amount: Money,
    /// Fee.
    pub fee: Money,
    /// Tax.
    pub tax: Money,
    /// Parties, already masked.
    pub parties: Vec<String>,
    /// Network reference.
    pub network_ref: Option<String>,
    /// Booking time.
    pub booked_at: Option<Instant>,
}

/// The settings of the module as the registry gives them.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// `account.balanceCache`.
    pub balance_cache: Duration,
    /// `account.staleAfter`.
    pub stale_after: Duration,
    /// `account.rateMaxAge`.
    pub rate_max_age: Duration,
    /// `account.indexLag`.
    pub index_lag: Duration,
    /// `account.historyOnline`, in months.
    pub history_online: u32,
    /// `account.closedKeep`.
    pub closed_keep: Duration,
    /// `account.verifyRateLimit`, per minute.
    pub verify_rate: u32,
    /// The time-out of one call to a source.
    pub source_wait: Duration,
    /// `account.olderWait`: the time of one run that fetches older history.
    pub older_wait: Duration,
    /// The main currency of the institution.
    pub main_currency: Currency,
}

const DAY: u64 = 86_400;

impl Settings {
    /// The same within the bounds of the module document.
    #[must_use]
    pub fn bounded(self) -> Self {
        let clamp = |value: Duration, low: u64, high: u64| {
            value.clamp(Duration::from_secs(low), Duration::from_secs(high))
        };
        Self {
            balance_cache: clamp(self.balance_cache, 0, 60),
            stale_after: clamp(self.stale_after, 60, DAY),
            rate_max_age: clamp(self.rate_max_age, 300, DAY.saturating_mul(3)),
            index_lag: clamp(self.index_lag, 10, 900),
            history_online: self.history_online.clamp(13, 84),
            closed_keep: clamp(self.closed_keep, 0, DAY.saturating_mul(2557)),
            verify_rate: self.verify_rate.clamp(5, 300),
            source_wait: self.source_wait,
            older_wait: clamp(self.older_wait, 60, 3600),
            main_currency: self.main_currency,
        }
    }
}

/// The other modules and services that this one reads.
pub trait Sources: Send + Sync {
    /// The balance of a wallet or bank account.
    fn balance<'a>(&'a self, target: Target<'a>) -> Asking<'a, Reading>;
    /// The accounts of the bank customer proven for the party, and those it is a holder of.
    fn bank_accounts(&self, party: PartyId) -> Asking<'_, Vec<CoreAccount>>;
    /// Movements and core entries of a thing, from a time on or all.
    fn history<'a>(&'a self, target: Target<'a>, since: Option<Instant>) -> Asking<'a, History>;
    /// A movement as it is now; nothing if there is none.
    fn movement(&self, id: MovementId) -> Asking<'_, Option<Movement>>;
    /// The mid rate and its time; nothing if there is none.
    fn rate(&self, base: Currency, quote: Currency) -> Asking<'_, Option<(Rate, Instant)>>;
    /// A document as PDF or picture, from exactly the values of `content`.
    fn render<'a>(
        &'a self,
        content: &'a str,
        token: &'a str,
        format: AccountFormat,
        language: &'a Language,
    ) -> Asking<'a, Vec<u8>>;
    /// Reason class and next step for a reason code of the core, by the table of the connector.
    fn reason(&self, core_code: &str) -> Option<(Code, Code)>;
    /// Tells staff of a reason code that no table has.
    fn report_unknown(&self, core_code: &str) -> Asking<'_, ()>;
    /// The settings.
    fn settings(&self) -> Settings;
}

/// The answer, or [`SourceDown`] after the time-out.
pub(crate) async fn within<T>(wait: Duration, asking: Asking<'_, T>) -> Result<T, SourceDown> {
    tokio::time::timeout(wait, asking)
        .await
        .unwrap_or(Err(SourceDown))
}

/// Those asked and not yet answered, each with what it was asked for.
pub(crate) type Running<'a, T> = Vec<(usize, Asking<'a, T>)>;

/// The next answer to come; nothing when none is waited for or the time is over. A source that
/// is silent holds up no other.
pub(crate) async fn next_answer<T>(
    running: &mut Running<'_, T>,
    over: &mut Pin<Box<tokio::time::Sleep>>,
) -> Option<(usize, Result<T, SourceDown>)> {
    poll_fn(|cx| {
        for at in 0..running.len() {
            if let Some((what, asking)) = running.get_mut(at)
                && let Poll::Ready(answer) = asking.as_mut().poll(cx)
            {
                let what = *what;
                drop(running.swap_remove(at));
                return Poll::Ready(Some((what, answer)));
            }
        }
        if running.is_empty() || over.as_mut().poll(cx).is_ready() {
            Poll::Ready(None)
        } else {
            Poll::Pending
        }
    })
    .await
}

/// All futures at once, their answers in the order given.
pub(crate) async fn together<F: Future + Unpin>(work: Vec<F>) -> Vec<F::Output> {
    let mut slots: Vec<(Option<F>, Option<F::Output>)> = work
        .into_iter()
        .map(|future| (Some(future), None))
        .collect();
    poll_fn(|cx| {
        let mut waiting = false;
        for (future, answer) in &mut slots {
            if let Some(running) = future {
                match Pin::new(running).poll(cx) {
                    Poll::Ready(done) => {
                        *answer = Some(done);
                        *future = None;
                    }
                    Poll::Pending => waiting = true,
                }
            }
        }
        if waiting {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await;
    slots.into_iter().filter_map(|(_, answer)| answer).collect()
}
