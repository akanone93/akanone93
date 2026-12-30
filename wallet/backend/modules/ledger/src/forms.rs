// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Between the types of the interface and those of the module.

use crate::{
    Change, ChangeResult, HoldEnding, HoldPlacement, LedgerChange, LedgerChangeResult, LedgerHold,
    LedgerHoldPlacement, LedgerJournal, LedgerLine, StoredHold, StoredJournal, StoredLine,
};

/// A line that waits for the roll-up of a busy account has no position yet: its `account_seq`
/// is 0 and its balance is absent.
pub(crate) fn line(line: &StoredLine) -> LedgerLine {
    LedgerLine {
        journal_id: line.journal_id,
        line_no: line.line_no,
        account_id: line.account_id,
        side: line.side,
        amount: line.amount,
        account_seq: line.account_seq.unwrap_or(0),
        balance_after: line.balance_after,
    }
}

pub(crate) fn journal(journal: StoredJournal) -> LedgerJournal {
    LedgerJournal {
        id: journal.id,
        source_key: journal.source_key,
        movement_id: journal.movement_id,
        rule: journal.rule,
        kind: journal.kind,
        reverses: journal.reverses,
        business_date: journal.business_date,
        value_date: journal.value_date,
        posted_at: journal.posted_at,
        block_no: journal.block_no,
        lines: journal.lines.iter().map(line).collect(),
    }
}

pub(crate) fn hold(hold: &StoredHold) -> LedgerHold {
    LedgerHold {
        id: hold.id,
        account_id: hold.account_id,
        amount: hold.amount,
        captured: hold.captured,
        released: hold.released,
        state: hold.state,
        movement_id: hold.movement_id,
        expires_at: hold.expires_at,
    }
}

/// The interface names no ending, so its holds never end by time: the money stays held until a
/// capture or a release (`LED-037`).
pub(crate) fn placement(placement: &LedgerHoldPlacement) -> HoldPlacement {
    HoldPlacement {
        account_id: placement.account_id,
        amount: placement.amount,
        movement_id: placement.movement_id,
        expires_at: placement.expires_at,
        ending: HoldEnding::Decision,
    }
}

pub(crate) fn change(change: LedgerChange) -> Change {
    match change {
        LedgerChange::Posting(posting) => Change::Posting(posting),
        LedgerChange::Placement(new) => Change::Placement(placement(&new)),
        LedgerChange::Release(release) => Change::Release(release),
        LedgerChange::Extension(extension) => Change::Extension(extension),
    }
}

pub(crate) fn result(result: ChangeResult) -> LedgerChangeResult {
    match result {
        ChangeResult::Journal(stored) => LedgerChangeResult::Journal(journal(stored)),
        ChangeResult::Hold(stored) => LedgerChangeResult::Hold(hold(&stored)),
    }
}
