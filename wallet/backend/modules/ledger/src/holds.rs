// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Holds: reserving an amount and using, giving back or prolonging it.

use kit_db::{RowId, Tx};
use kit_ids::{HoldId, Instant, LedgerAccountId, MovementId};
use kit_money::Money;

use crate::intent::Intent;
use crate::queries::{
    AccountsOfHolds, CaptureOfHold, ChangeOfHold, ExtendHold, PlaceHold, ReleaseHold, SweepHolds,
};
use crate::refusal::outcome;
use crate::source::Source;
use crate::values::{Key, count, instant, known, money};
use crate::{
    CaptureHoldRequest, Event, ExtendHoldRequest, Fault, HoldOverdue, Ledger, LedgerBalance,
    LedgerEvent, LedgerHoldExpired, LedgerHoldExtension, LedgerHoldRelease, LedgerHoldState,
    PostRequest, ReleaseHoldRequest, StoredJournal,
};

kit_contract::codes! {
    /// What happens to the rest of a hold when its time passes.
    pub enum HoldEnding {
        /// It becomes available again.
        Time = "LEDGER_HOLD_ENDING_TIME", "time";
        /// It stays held until a capture or a release.
        Decision = "LEDGER_HOLD_ENDING_DECISION", "decision";
    }
}

/// A hold that a caller asks for. `LedgerHoldPlacement` of the interface has no `ending` yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoldPlacement {
    /// The account of the hold.
    pub account_id: LedgerAccountId,
    /// The amount, above zero.
    pub amount: Money,
    /// The movement of the hold.
    pub movement_id: MovementId,
    /// When the hold ends or becomes overdue.
    pub expires_at: Instant,
    /// What happens then.
    pub ending: HoldEnding,
}

/// A hold as it was after a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredHold {
    /// The hold.
    pub id: HoldId,
    /// The account of the hold.
    pub account_id: LedgerAccountId,
    /// The amount that was reserved.
    pub amount: Money,
    /// The part that was used.
    pub captured: Money,
    /// The part that was given back.
    pub released: Money,
    /// The state.
    pub state: LedgerHoldState,
    /// The movement of the hold.
    pub movement_id: MovementId,
    /// When the hold ends or becomes overdue.
    pub expires_at: Instant,
    /// What happens then.
    pub ending: HoldEnding,
}

/// A hold and the balance of its account, both as they were after the change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoldAndBalance {
    /// The hold.
    pub hold: StoredHold,
    /// The balance.
    pub balance: LedgerBalance,
}

type HoldRow = (
    RowId,
    RowId,
    i64,
    String,
    i64,
    i64,
    String,
    RowId,
    i64,
    String,
    i64,
    i64,
    i64,
    i64,
    i64,
);

fn hold(row: Option<HoldRow>) -> Result<HoldAndBalance, Fault> {
    let row = row.ok_or(Fault::Damaged("answer"))?;
    let (id, account, amount, unit, captured, released, state, movement, expires, ending, ..) =
        &row;
    let (.., booked, held, available, last_seq, at) = &row;
    let account_id = LedgerAccountId::read(*account)?;
    Ok(HoldAndBalance {
        hold: StoredHold {
            id: HoldId::read(*id)?,
            account_id,
            amount: money(unit, *amount)?,
            captured: money(unit, *captured)?,
            released: money(unit, *released)?,
            state: known(LedgerHoldState::of(state))?,
            movement_id: MovementId::read(*movement)?,
            expires_at: instant(*expires)?,
            ending: known(HoldEnding::of(ending))?,
        },
        balance: LedgerBalance {
            account_id,
            booked: money(unit, *booked)?,
            held: money(unit, *held)?,
            available: money(unit, *available)?,
            last_seq: count(*last_seq)?,
            as_of: instant(*at)?,
        },
    })
}

impl Ledger {
    /// Reserves an amount: the available balance falls at once, the booked one stays.
    ///
    /// # Errors
    /// `AccountNotFound`, `CurrencyMismatch`, `AccountClosed`, `AccountBlocked`,
    /// `InsufficientFunds`; `KeyReused` for a known key with other content; `InvalidRequest`
    /// for an amount that is not above zero, an expiry in the past and, with the ending
    /// `time`, one later than `ledger.holdMaxLifetime`.
    pub async fn place_hold(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        placement: &HoldPlacement,
    ) -> Result<HoldAndBalance, Fault> {
        self.lock_rows(tx, &[placement.account_id.row()]).await?;
        self.place(tx, intent, placement).await
    }

    pub(crate) async fn place(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        placement: &HoldPlacement,
    ) -> Result<HoldAndBalance, Fault> {
        let amount = placement.amount;
        if amount.minor_units() <= 0 {
            return Err(Fault::invalid("amount"));
        }
        let account = placement.account_id.row();
        let longest = i64::from(self.settings().hold_max_lifetime());
        let (word, _, available) = tx
            .optional::<PlaceHold>((
                HoldId::new(&*self.clock, &*self.random).row(),
                account,
                amount.minor_units(),
                amount.currency().code(),
                placement.movement_id.row(),
                placement.expires_at.unix_millis(),
                placement.ending.code(),
                intent.module.as_str(),
                intent.key.as_str(),
                longest,
            ))
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        let available = available.map(|units| Money::new(amount.currency(), units));
        outcome(&word, Some(account), available)?;
        changed(tx, intent).await
    }

    /// Uses a hold together with the journal that needs it; both are stored or neither. The
    /// same as [`post`](Self::post) with one more capture.
    ///
    /// # Errors
    /// Those of [`post`](Self::post).
    pub async fn capture_hold(
        &self,
        tx: &mut Tx<'_>,
        request: &CaptureHoldRequest,
    ) -> Result<(StoredHold, StoredJournal), Fault> {
        let mut posting = request.posting.clone();
        posting.captures.push(request.capture.clone());
        let journal = self.post(tx, &PostRequest { posting }).await?;
        let key = (journal.id.row(), request.capture.hold_id.row());
        let row = Source::Writing(tx).optional::<CaptureOfHold>(key).await?;
        Ok((hold(row)?.hold, journal))
    }

    /// Gives back an amount of a hold, or its whole rest.
    ///
    /// # Errors
    /// `NotFound`, `HoldNotActive`, `HoldExceeded`, `CurrencyMismatch`; `KeyReused` for a
    /// known key with other content; `InvalidRequest` for an amount that is not above zero.
    pub async fn release_hold(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        request: &ReleaseHoldRequest,
    ) -> Result<HoldAndBalance, Fault> {
        let accounts = self
            .accounts_of_holds(tx, &[request.release.hold_id])
            .await?;
        self.lock_rows(tx, &accounts).await?;
        self.release(tx, intent, &request.release).await
    }

    pub(crate) async fn release(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        release: &LedgerHoldRelease,
    ) -> Result<HoldAndBalance, Fault> {
        let units = release.amount.map(Money::minor_units);
        let unit = release.amount.map(|amount| amount.currency().code());
        let (word,) = tx
            .optional::<ReleaseHold>((release.hold_id.row(), units, unit, intent.key.as_str()))
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        outcome(&word, None, None)?;
        changed(tx, intent).await
    }

    /// Moves the end of a hold to a later time.
    ///
    /// # Errors
    /// `NotFound`, `NotAllowed` for a module that did not place the hold, `HoldNotActive`;
    /// `KeyReused` for a known key with other content; `InvalidRequest` for an end that is not
    /// later and, with the ending `time`, one later than `ledger.holdMaxLifetime` after the
    /// creation.
    pub async fn extend_hold(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        request: &ExtendHoldRequest,
    ) -> Result<StoredHold, Fault> {
        let accounts = self
            .accounts_of_holds(tx, &[request.extension.hold_id])
            .await?;
        self.lock_rows(tx, &accounts).await?;
        self.extend(tx, intent, &request.extension).await
    }

    pub(crate) async fn extend(
        &self,
        tx: &mut Tx<'_>,
        intent: &Intent,
        extension: &LedgerHoldExtension,
    ) -> Result<StoredHold, Fault> {
        let longest = i64::from(self.settings().hold_max_lifetime());
        let (word,) = tx
            .optional::<ExtendHold>((
                extension.hold_id.row(),
                extension.expires_at.unix_millis(),
                intent.module.as_str(),
                intent.key.as_str(),
                longest,
            ))
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        outcome(&word, None, None)?;
        Ok(changed(tx, intent).await?.hold)
    }

    /// The accounts of these holds; an unknown hold is refused later, by its change.
    pub(crate) async fn accounts_of_holds(
        &self,
        tx: &mut Tx<'_>,
        holds: &[HoldId],
    ) -> Result<Vec<RowId>, Fault> {
        let rows: Vec<RowId> = holds.iter().map(|id| id.row()).collect();
        let accounts = tx.all::<AccountsOfHolds>((&rows,)).await?;
        Ok(accounts.into_iter().map(|(account,)| account).collect())
    }

    /// Ends holds whose time has passed and tells about overdue ones, each once for each
    /// expiry time. Handles at most `most` holds, the oldest first, and answers how many there
    /// were. To be done at least every 30 s, and again at once while it answers `most`.
    ///
    /// # Errors
    /// Every `DbError` as `Database`.
    pub async fn sweep_holds(&self, tx: &mut Tx<'_>, most: u16) -> Result<usize, Fault> {
        let swept = tx.all::<SweepHolds>((i32::from(most),)).await?;
        for (id, movement, kind, units, unit, expires) in &swept {
            let (hold_id, movement_id) = (HoldId::read(*id)?, MovementId::read(*movement)?);
            let rest = money(unit, *units)?;
            let event = match kind.as_str() {
                "expired" => LedgerEvent::HoldExpired(LedgerHoldExpired {
                    hold_id,
                    movement_id,
                    released: rest,
                })
                .into(),
                "overdue" => Event::HoldOverdue(HoldOverdue {
                    hold_id,
                    movement_id,
                    held: rest,
                    expires_at: instant(*expires)?,
                }),
                _ => return Err(Fault::Damaged("kind of a change")),
            };
            self.tell(tx, event).await?;
        }
        Ok(swept.len())
    }
}

/// The result of the change with this key, now or before.
async fn changed(tx: &mut Tx<'_>, intent: &Intent) -> Result<HoldAndBalance, Fault> {
    let key = (intent.key.as_str(),);
    hold(Source::Writing(tx).optional::<ChangeOfHold>(key).await?)
}
