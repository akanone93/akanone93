// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One-time numbers. Only their hash is stored.

use proofs::{Hash, Instant, PartyId, PinPurpose, Word as _};

use super::{At, Tx};
use crate::PinError;

/// What a number was given out for.
pub(crate) struct Bound<'a> {
    pub(crate) party: Option<&'a PartyId>,
    pub(crate) purpose: PinPurpose,
    pub(crate) signed_hash: Hash,
}

pub(crate) async fn insert(
    tx: &Tx<'_>,
    number: &[u8; 32],
    bound: &Bound<'_>,
    ends_at: Instant,
) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.one_time_number (hash, party_id, purpose, signed_hash, ends_at) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .await?;
    let hash = Hash::of(number);
    tx.execute(
        &statement,
        &[
            &hash.as_bytes().as_slice(),
            &bound.party.map(PartyId::write),
            &bound.purpose.write(),
            &bound.signed_hash.as_bytes().as_slice(),
            &At(ends_at),
        ],
    )
    .await?;
    Ok(())
}

/// Marks a number as used. Refused if it is unknown, used, over or for something else.
pub(crate) async fn spend(
    tx: &Tx<'_>,
    number: &[u8; 32],
    bound: &Bound<'_>,
    now: Instant,
    key: &str,
) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached(
            "UPDATE pin.one_time_number SET used_by = $1 \
             WHERE hash = $2 AND used_by IS NULL AND ends_at > $3 AND purpose = $4 \
             AND signed_hash = $5 AND (party_id IS NULL OR party_id = $6)",
        )
        .await?;
    let hash = Hash::of(number);
    let spent = tx
        .execute(
            &statement,
            &[
                &key,
                &hash.as_bytes().as_slice(),
                &At(now),
                &bound.purpose.write(),
                &bound.signed_hash.as_bytes().as_slice(),
                &bound.party.map(PartyId::write),
            ],
        )
        .await?;
    if spent == 1 {
        Ok(())
    } else {
        Err(PinError::EnvelopeInvalid)
    }
}
