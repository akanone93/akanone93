// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading of the rows of unclaimed money.

use kit_contract::{Code, EntityRef, UuidText};
use kit_db::{IdempotencyKey, RowId};
use kit_ids::{BusinessDate, Instant, LedgerAccountId, MovementId, PartyId, WalletId};
use kit_money::{Currency, Money};

use crate::moved::uuid_text;
use crate::{Fault, WalletUnclaimedCause, WalletUnclaimedItem, WalletUnclaimedState};

/// One step that must be booked.
pub(super) struct Step {
    pub(super) name: String,
    pub(super) debit: Option<LedgerAccountId>,
    pub(super) credit: Option<LedgerAccountId>,
    pub(super) currency: Currency,
    pub(super) amount: i64,
    pub(super) key: Code,
}

pub(super) fn damaged() -> Fault {
    Fault::Damaged("unclaimed")
}

pub(super) fn item_row(item: &UuidText) -> Result<RowId, Fault> {
    let key = IdempotencyKey::parse(item.as_str()).map_err(Fault::General)?;
    Ok(key.row())
}

pub(super) fn wallet_id(row: RowId) -> Result<WalletId, Fault> {
    WalletId::from_bytes(*row.as_bytes()).map_err(|_| damaged())
}

pub(super) fn account_id(row: Option<RowId>) -> Result<Option<LedgerAccountId>, Fault> {
    row.map(|row| LedgerAccountId::from_bytes(*row.as_bytes()).map_err(|_| damaged()))
        .transpose()
}

pub(super) fn movement_id(row: Option<RowId>) -> Result<Option<MovementId>, Fault> {
    row.map(|row| MovementId::from_bytes(*row.as_bytes()).map_err(|_| damaged()))
        .transpose()
}

type ItemRow = (
    RowId,
    RowId,
    String,
    String,
    i64,
    Option<String>,
    Option<RowId>,
    Option<RowId>,
    Option<RowId>,
    Option<i64>,
    Option<String>,
    Option<String>,
    String,
);

pub(super) fn item(row: ItemRow) -> Result<WalletUnclaimedItem, Fault> {
    let state = row.5.ok_or_else(damaged)?;
    let state = WalletUnclaimedState::ALL
        .iter()
        .find(|known| known.code() == state);
    let receiver = row.8.map(wallet_id).transpose()?;
    let receiver = receiver.map(|id| EntityRef::parse(&id.to_string()));
    let currency = Currency::parse(&row.3).map_err(|_| damaged())?;
    let claimed = row.9.map(Instant::from_unix_millis).transpose();
    let handed = row.10.map(|day| BusinessDate::parse(&day)).transpose();
    let authority = row.11.map(|code| Code::parse(&code)).transpose();
    Ok(WalletUnclaimedItem {
        id: uuid_text(&row.0)?,
        wallet_id: wallet_id(row.1)?,
        party_id: PartyId::parse(&row.2).map_err(|_| damaged())?,
        amount: Money::new(currency, row.4),
        cause: *WalletUnclaimedCause::ALL
            .iter()
            .find(|known| known.code() == row.12)
            .ok_or_else(damaged)?,
        movement_in: movement_id(row.6)?,
        movement_out: movement_id(row.7)?,
        receiver_ref: receiver.transpose().map_err(|_| damaged())?,
        claimed_at: claimed.map_err(|_| damaged())?,
        handed_over_on: handed.map_err(|_| damaged())?,
        authority_ref: authority.map_err(|_| damaged())?,
        state: *state.ok_or_else(damaged)?,
    })
}

type StepRow = (
    Option<String>,
    Option<String>,
    Option<RowId>,
    Option<RowId>,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<RowId>,
    Option<RowId>,
);

pub(super) fn step(row: StepRow) -> Result<Step, Fault> {
    let (_, name, debit, credit, currency, amount, key, ..) = row;
    let currency = currency.ok_or_else(damaged)?;
    Ok(Step {
        name: name.ok_or_else(damaged)?,
        debit: account_id(debit)?,
        credit: account_id(credit)?,
        currency: Currency::parse(&currency).map_err(|_| damaged())?,
        amount: amount.ok_or_else(damaged)?,
        key: Code::parse(&key.ok_or_else(damaged)?).map_err(|_| damaged())?,
    })
}
