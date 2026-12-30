// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Recoveries, with the waiting time on the clock of this service.

use proofs::{ApprovalId, Instant, PartyId, Word as _};

use super::{At, ODD_ROW, Tx, word};
use crate::PinError;

/// A recovery that can still set a PIN.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Open {
    pub(crate) party: PartyId,
    pub(crate) wait_until: Instant,
    pub(crate) expires_at: Instant,
}

/// What the service knows about a recovery.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Recovery {
    Unknown,
    Open(Open),
    Ended,
}

/// How a recovery ends.
#[derive(Clone, Copy)]
pub(crate) enum End {
    Completed,
    Stopped,
}

impl End {
    const fn name(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Stopped => "stopped",
        }
    }
}

pub(crate) async fn find(tx: &Tx<'_>, id: &ApprovalId) -> Result<Recovery, PinError> {
    let statement = tx
        .prepare_cached(
            "SELECT party_id::text, wait_until, expires_at, result FROM pin.recovery \
             WHERE approval_id = $1 FOR UPDATE",
        )
        .await?;
    let Some(row) = tx.query_opt(&statement, &[&id.write()]).await? else {
        return Ok(Recovery::Unknown);
    };
    if row.try_get::<_, Option<&str>>(3)?.is_some() {
        return Ok(Recovery::Ended);
    }
    Ok(Recovery::Open(Open {
        party: word(row.try_get(0)?)?,
        wait_until: row.try_get::<_, At>(1)?.0,
        expires_at: row.try_get::<_, At>(2)?.0,
    }))
}

/// Opens a recovery. An earlier one of the same person ends, so that only one waits.
pub(crate) async fn open(
    tx: &Tx<'_>,
    id: &ApprovalId,
    open: &Open,
    now: Instant,
) -> Result<(), PinError> {
    let earlier = tx
        .prepare_cached(
            "UPDATE pin.recovery SET result = 'stopped', ended_at = $2 \
             WHERE party_id = $1 AND result IS NULL",
        )
        .await?;
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.recovery \
             (approval_id, party_id, started_at, wait_until, expires_at) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .await?;
    let party = open.party.write();
    tx.execute(&earlier, &[&party, &At(now)]).await?;
    tx.execute(
        &statement,
        &[
            &id.write(),
            &party,
            &At(now),
            &At(open.wait_until),
            &At(open.expires_at),
        ],
    )
    .await?;
    Ok(())
}

/// Ends a recovery for good. One that was never opened leaves its name, so that it cannot be
/// opened or completed later.
pub(crate) async fn end(
    tx: &Tx<'_>,
    id: &ApprovalId,
    party: Option<&PartyId>,
    end: End,
    now: Instant,
) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.recovery (approval_id, party_id, result, ended_at) \
             VALUES ($1, $2, $3, $4) ON CONFLICT (approval_id) DO UPDATE \
             SET result = EXCLUDED.result, ended_at = EXCLUDED.ended_at \
             WHERE recovery.result IS NULL",
        )
        .await?;
    let party = party.map(PartyId::write);
    let ended = tx
        .execute(&statement, &[&id.write(), &party, &end.name(), &At(now)])
        .await?;
    if ended == 1 { Ok(()) } else { Err(ODD_ROW) }
}
