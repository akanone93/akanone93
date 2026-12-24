// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Journals and lines as they are stored.
//!
//! `LedgerLine` of the interface has a position for every line. A line of a busy account gets
//! its position only with the roll-up, so these types can leave it out.

use kit_contract::Code;
use kit_db::RowId;
use kit_ids::{BusinessDate, Instant, JournalId, LedgerAccountId, MovementId};
use kit_money::Money;

use crate::queries::{FindJournal, LinesOfJournal};
use crate::source::Source;
use crate::values::{Key, code, count, date, instant, known, money};
use crate::{Fault, LedgerSide};

/// A line as it is stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredLine {
    /// The journal of the line.
    pub journal_id: JournalId,
    /// Position within the journal, from 1.
    pub line_no: u32,
    /// The account of the line.
    pub account_id: LedgerAccountId,
    /// The side of the line.
    pub side: LedgerSide,
    /// The amount, above zero.
    pub amount: Money,
    /// Position within the account, from 1, without gaps. Nothing while the line waits for the
    /// roll-up of a busy account.
    pub account_seq: Option<u64>,
    /// The booked balance after the line. Nothing while the line waits for the roll-up.
    pub balance_after: Option<Money>,
}

/// A journal as it is stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredJournal {
    /// The journal.
    pub id: JournalId,
    /// Movement, step and purpose.
    pub source_key: Code,
    /// The movement that explains the journal.
    pub movement_id: MovementId,
    /// Name and version of the posting rule.
    pub rule: Code,
    /// The kind of the journal.
    pub kind: Code,
    /// The journal that this one reverses.
    pub reverses: Option<JournalId>,
    /// The day that was open when it was stored.
    pub business_date: BusinessDate,
    /// The date from which the amount counts.
    pub value_date: BusinessDate,
    /// When it was stored, by the clock of the database.
    pub posted_at: Instant,
    /// The block of the seal. Nothing until it is sealed.
    pub block_no: Option<u64>,
    /// All lines in their order.
    pub lines: Vec<StoredLine>,
}

/// Journal, number, account, side, amount, currency, position, balance, time.
pub(crate) type LineRow = (
    RowId,
    i32,
    RowId,
    String,
    i64,
    String,
    Option<i64>,
    Option<i64>,
    i64,
);

pub(crate) fn line(row: &LineRow) -> Result<StoredLine, Fault> {
    let (journal, line_no, account, side, amount, currency, seq, balance, _) = row;
    Ok(StoredLine {
        journal_id: JournalId::read(*journal)?,
        line_no: u32::try_from(*line_no).map_err(|_| Fault::Damaged("line number"))?,
        account_id: LedgerAccountId::read(*account)?,
        side: known(LedgerSide::of(side))?,
        amount: money(currency, *amount)?,
        account_seq: seq.map(count).transpose()?,
        balance_after: balance.map(|units| money(currency, units)).transpose()?,
    })
}

/// Reads a journal with its lines; nothing for an unknown one.
pub(crate) async fn journal(
    source: &mut Source<'_, '_>,
    id: RowId,
) -> Result<Option<StoredJournal>, Fault> {
    let Some(row) = source.optional::<FindJournal>((id,)).await? else {
        return Ok(None);
    };
    let (id, source_key, movement, rule, kind, reverses, business, value, posted, block) = row;
    let lines = source.all::<LinesOfJournal>((id,)).await?;
    Ok(Some(StoredJournal {
        id: JournalId::read(id)?,
        source_key: code(&source_key)?,
        movement_id: MovementId::read(movement)?,
        rule: code(&rule)?,
        kind: code(&kind)?,
        reverses: reverses.map(JournalId::read).transpose()?,
        business_date: date(&business)?,
        value_date: date(&value)?,
        posted_at: instant(posted)?,
        block_no: block.map(count).transpose()?,
        lines: lines.iter().map(line).collect::<Result<_, _>>()?,
    }))
}
