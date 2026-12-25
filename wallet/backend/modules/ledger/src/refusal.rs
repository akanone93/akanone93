// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The words with which the functions of the database refuse, and what they mean.

use kit_db::RowId;
use kit_errors::GeneralError;
use kit_ids::LedgerAccountId;
use kit_money::Money;

use crate::values::Key;
use crate::{Fault, LedgerError};

/// Whether something was done now or at an earlier request with the same key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Done {
    /// Now.
    Now,
    /// Before; nothing was changed.
    Before,
}

/// Reads an outcome. `account` and `available` are what the refusal names.
pub(crate) fn outcome(
    word: &str,
    account: Option<RowId>,
    available: Option<Money>,
) -> Result<Done, Fault> {
    let account_id = || match account {
        Some(row) => LedgerAccountId::read(row),
        None => Err(Fault::Damaged("account of a refusal")),
    };
    let refusal = match word {
        "DONE" => return Ok(Done::Now),
        "SAME" => return Ok(Done::Before),
        "JOURNAL_UNBALANCED" => LedgerError::JournalUnbalanced,
        "ACCOUNT_NOT_FOUND" => LedgerError::AccountNotFound,
        "ACCOUNT_BLOCKED" => LedgerError::AccountBlocked {
            account_id: account_id()?,
        },
        "ACCOUNT_CLOSED" => LedgerError::AccountClosed {
            account_id: account_id()?,
        },
        "INSUFFICIENT_FUNDS" => LedgerError::InsufficientFunds {
            account_id: account_id()?,
            available: available.ok_or(Fault::Damaged("amount of a refusal"))?,
        },
        "CURRENCY_MISMATCH" => LedgerError::CurrencyMismatch,
        "HOLD_NOT_ACTIVE" => LedgerError::HoldNotActive,
        "HOLD_EXCEEDED" => LedgerError::HoldExceeded,
        "DAY_CLOSED" => LedgerError::DayClosed,
        "ALREADY_REVERSED" => LedgerError::AlreadyReversed,
        "ACCOUNT_NOT_EMPTY" => LedgerError::AccountNotEmpty,
        "TOO_MANY_LINES" => LedgerError::TooManyLines,
        other => return Err(general(other)),
    };
    Err(Fault::Refused(refusal))
}

fn general(word: &str) -> Fault {
    let field = match word {
        "KEY_REUSED" => return Fault::General(GeneralError::KeyReused),
        "NOT_ALLOWED" => return Fault::General(GeneralError::NotAllowed),
        "HOLD_NOT_FOUND" | "JOURNAL_NOT_FOUND" => return Fault::General(GeneralError::NotFound),
        "INVALID" => "status",
        "INVALID_LINES" => "lines",
        "INVALID_CAPTURES" => "captures",
        "INVALID_KIND" => "kind",
        "INVALID_RULE" => "rule",
        "INVALID_VALUE_DATE" => "value_date",
        "INVALID_EXPIRES_AT" => "expires_at",
        "INVALID_AMOUNT" => "amount",
        _ => return Fault::Damaged("outcome"),
    };
    Fault::invalid(field)
}
