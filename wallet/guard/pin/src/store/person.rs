// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The present PIN of a person, its counter and the last PINs.

use proofs::{Instant, PartyId, PinWay, Text, Word as _};
use tokio_postgres::Row;

use super::{At, ODD_ROW, Tx, word};
use crate::PinError;
use crate::rules::count::{Count, State};

/// The stored form of a PIN.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Stored {
    pub(crate) salt: [u8; 16],
    pub(crate) mac: [u8; 32],
    pub(crate) key: Text,
}

/// The present PIN with its counter.
#[derive(Clone)]
pub(crate) struct Verifier {
    pub(crate) stored: Stored,
    pub(crate) count: Count,
    /// Rises when the counter begins again.
    pub(crate) round: i64,
    pub(crate) set_at: Instant,
    pub(crate) way: PinWay,
}

const COLUMNS: usize = 10;

pub(crate) async fn verifier(tx: &Tx<'_>, party: &PartyId) -> Result<Option<Verifier>, PinError> {
    let statement = tx
        .prepare_cached(
            "SELECT salt, mac, mac_key, state, tries, last_try_at, wait_until, round, pin_set, \
             pin_way::text FROM pin.verifier WHERE party_id = $1",
        )
        .await?;
    let row = tx.query_opt(&statement, &[&party.write()]).await?;
    row.map(|row| read(&row)).transpose()
}

fn read(row: &Row) -> Result<Verifier, PinError> {
    if row.len() != COLUMNS {
        return Err(ODD_ROW);
    }
    let instant = |at: Option<At>| at.map(|At(at)| at);
    let state = match row.try_get::<_, &str>(3)? {
        "active" => State::Active,
        "locked" => State::Locked,
        "ended" => State::Ended,
        _ => return Err(ODD_ROW),
    };
    Ok(Verifier {
        stored: stored(row, 0)?,
        count: Count {
            state,
            tries: u32::try_from(row.try_get::<_, i16>(4)?).map_err(|_| ODD_ROW)?,
            last_try_at: instant(row.try_get(5)?),
            wait_until: instant(row.try_get(6)?),
        },
        round: row.try_get(7)?,
        set_at: row.try_get::<_, At>(8)?.0,
        way: word(row.try_get(9)?)?,
    })
}

/// The three columns of a stored PIN, from this one on.
fn stored(row: &Row, first: usize) -> Result<Stored, PinError> {
    let column = |further: usize| first.saturating_add(further);
    let salt: &[u8] = row.try_get(column(0))?;
    let mac: &[u8] = row.try_get(column(1))?;
    Ok(Stored {
        salt: salt.try_into().map_err(|_| ODD_ROW)?,
        mac: mac.try_into().map_err(|_| ODD_ROW)?,
        key: word(row.try_get(column(2))?)?,
    })
}

const fn state(state: State) -> &'static str {
    match state {
        State::Active => "active",
        State::Locked => "locked",
        State::Ended => "ended",
    }
}

/// Writes counter and round. The database allows only the steps of an attempt.
pub(crate) async fn set_count(
    tx: &Tx<'_>,
    party: &PartyId,
    count: &Count,
    round: i64,
) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached(
            "UPDATE pin.verifier SET state = $2, tries = $3, last_try_at = $4, wait_until = $5, \
             round = $6 WHERE party_id = $1",
        )
        .await?;
    let changed = tx
        .execute(
            &statement,
            &[
                &party.write(),
                &state(count.state),
                &tries(count)?,
                &count.last_try_at.map(At),
                &count.wait_until.map(At),
                &round,
            ],
        )
        .await?;
    if changed == 1 { Ok(()) } else { Err(ODD_ROW) }
}

fn tries(count: &Count) -> Result<i16, PinError> {
    i16::try_from(count.tries).map_err(|_| ODD_ROW)
}

/// Binds the same PIN to a newer key.
pub(crate) async fn rebind(tx: &Tx<'_>, party: &PartyId, stored: &Stored) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached(
            "UPDATE pin.verifier SET mac = $2, mac_key = $3 WHERE party_id = $1 AND salt = $4",
        )
        .await?;
    tx.execute(
        &statement,
        &[
            &party.write(),
            &stored.mac.as_slice(),
            &stored.key.as_str(),
            &stored.salt.as_slice(),
        ],
    )
    .await?;
    Ok(())
}

/// Sets a new PIN with a counter of zero, and keeps it among the last ones.
pub(crate) async fn replace(
    tx: &Tx<'_>,
    party: &PartyId,
    new: &Stored,
    set: (Instant, PinWay),
    keep: u32,
) -> Result<(), PinError> {
    let (set_at, way) = set;
    let party = party.write();
    let verifier = tx
        .prepare_cached(
            "INSERT INTO pin.verifier \
             (party_id, salt, mac, mac_key, state, tries, round, pin_set, pin_way) \
             VALUES ($1, $2, $3, $4, 'active', 0, 1, $5, $6::text) \
             ON CONFLICT (party_id) DO UPDATE SET salt = EXCLUDED.salt, mac = EXCLUDED.mac, \
             mac_key = EXCLUDED.mac_key, state = 'active', tries = 0, last_try_at = NULL, \
             wait_until = NULL, round = verifier.round + 1, pin_set = EXCLUDED.pin_set, \
             pin_way = EXCLUDED.pin_way",
        )
        .await?;
    let history = tx
        .prepare_cached(
            "INSERT INTO pin.history (party_id, pin_set, salt, mac, mac_key) \
             VALUES ($1, $5, $2, $3, $4)",
        )
        .await?;
    let old = tx
        .prepare_cached(
            "DELETE FROM pin.history WHERE party_id = $1 AND pin_set < \
             (SELECT pin_set FROM pin.history WHERE party_id = $1 \
              ORDER BY pin_set DESC OFFSET $2 LIMIT 1)",
        )
        .await?;
    let (salt, mac) = (new.salt.as_slice(), new.mac.as_slice());
    let (key, set_at) = (new.key.as_str(), At(set_at));
    tx.execute(
        &verifier,
        &[&party, &salt, &mac, &key, &set_at, &way.write()],
    )
    .await?;
    tx.execute(&history, &[&party, &salt, &mac, &key, &set_at])
        .await?;
    let last = i64::from(keep.saturating_sub(1));
    tx.execute(&old, &[&party, &last]).await?;
    Ok(())
}

/// The last PINs, the present one first.
pub(crate) async fn history(
    tx: &Tx<'_>,
    party: &PartyId,
    most: u32,
) -> Result<Vec<Stored>, PinError> {
    let statement = tx
        .prepare_cached(
            "SELECT salt, mac, mac_key FROM pin.history WHERE party_id = $1 \
             ORDER BY pin_set DESC LIMIT $2",
        )
        .await?;
    let rows = tx
        .query(&statement, &[&party.write(), &i64::from(most)])
        .await?;
    rows.iter().map(|row| stored(row, 0)).collect()
}

/// Leaves a trace for the watch.
pub(crate) async fn signal(
    tx: &Tx<'_>,
    kind: Signal,
    party: &PartyId,
    now: Instant,
) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached("INSERT INTO pin.signal (kind, party_id, at) VALUES ($1, $2, $3)")
        .await?;
    let kind = match kind {
        Signal::PinChanged => "pin_changed",
        Signal::PinLocked => "pin_locked",
        Signal::EnvelopeRefused => "envelope_refused",
        Signal::EnrolmentRefused => "enrolment_refused",
        Signal::RecoveryProofRefused => "recovery_proof_refused",
    };
    tx.execute(&statement, &[&kind, &party.write(), &At(now)])
        .await?;
    Ok(())
}

/// What the watch learns from this service.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Signal {
    PinChanged,
    PinLocked,
    EnvelopeRefused,
    EnrolmentRefused,
    RecoveryProofRefused,
}
