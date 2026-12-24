// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reports to the guard. A row stays open until the guard has confirmed it.

use proofs::{Instant, PartyId, Word as _};

use super::{At, ODD_ROW, Tx, word};
use crate::outside::PinReport;
use crate::store::answer::Set;
use crate::{Missing, PinError};

/// A report with the number of times that it was sent.
pub(crate) struct Due {
    pub(crate) report: PinReport,
    pub(crate) sent: u32,
}

/// Enters a report, in the transaction that sets the PIN.
pub(crate) async fn insert(
    tx: &Tx<'_>,
    party: &PartyId,
    set: &Set,
    now: Instant,
) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.report (party_id, pin_set, pin_way, sent, next_at) \
             VALUES ($1, $2, $3::text, 0, $4)",
        )
        .await?;
    tx.execute(
        &statement,
        &[&party.write(), &At(set.at), &set.way.write(), &At(now)],
    )
    .await?;
    Ok(())
}

/// The oldest open reports whose time has come.
pub(crate) async fn due(tx: &Tx<'_>, now: Instant, most: u32) -> Result<Vec<Due>, PinError> {
    let statement = tx
        .prepare_cached(
            "SELECT party_id::text, pin_set, pin_way::text, sent FROM pin.report \
             WHERE confirmed_at IS NULL AND next_at <= $1 ORDER BY next_at LIMIT $2",
        )
        .await?;
    let rows = tx.query(&statement, &[&At(now), &i64::from(most)]).await?;
    let read = |row: &tokio_postgres::Row| {
        Ok(Due {
            report: PinReport {
                party: word(row.try_get(0)?)?,
                set_at: row.try_get::<_, At>(1)?.0,
                way: word(row.try_get(2)?)?,
            },
            sent: u32::try_from(row.try_get::<_, i32>(3)?).map_err(|_| ODD_ROW)?,
        })
    };
    rows.iter().map(read).collect()
}

/// Notes that a report was sent: confirmed now, or due again later.
pub(crate) async fn sent(
    tx: &Tx<'_>,
    due: &Due,
    confirmed_at: Option<Instant>,
    next_at: Instant,
) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached(
            "UPDATE pin.report SET sent = $3, confirmed_at = $4, next_at = $5 \
             WHERE party_id = $1 AND pin_set = $2 AND confirmed_at IS NULL",
        )
        .await?;
    let sent = i32::try_from(due.sent.saturating_add(1))
        .map_err(|_| PinError::NotAvailable(Missing::Database))?;
    tx.execute(
        &statement,
        &[
            &due.report.party.write(),
            &At(due.report.set_at),
            &sent,
            &confirmed_at.map(At),
            &At(next_at),
        ],
    )
    .await?;
    Ok(())
}
