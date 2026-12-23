// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Phones that the service has confirmed with a PIN, persons who have money before their first
//! PIN, and proofs that have counted.

use proofs::{Hash, Instant, PartyId, Text, Word as _};
use tokio_postgres::Row;
use tokio_postgres::error::SqlState;

use super::{At, Tx, hash, word};
use crate::PinError;

/// A phone whose keys were confirmed with the PIN of the person.
#[derive(Clone)]
pub(crate) struct KnownPhone {
    pub(crate) phone_key: Hash,
    /// None for a phone without finger or face.
    pub(crate) approval_key: Option<Hash>,
    pub(crate) device: Text,
    pub(crate) since: Instant,
    /// It was the first one of the person.
    pub(crate) first: bool,
}

impl KnownPhone {
    /// The key with which this phone confirms.
    pub(crate) fn signer(&self) -> Hash {
        self.approval_key.unwrap_or(self.phone_key)
    }
}

/// The phones of a person that have not ended.
pub(crate) async fn known(tx: &Tx<'_>, party: &PartyId) -> Result<Vec<KnownPhone>, PinError> {
    let statement = tx
        .prepare_cached(
            "SELECT phone_key, approval_key, device_id, since, first FROM pin.known_phone \
             WHERE party_id = $1 AND ended_at IS NULL ORDER BY since DESC LIMIT 100",
        )
        .await?;
    let rows = tx.query(&statement, &[&party.write()]).await?;
    rows.iter().map(read).collect()
}

fn read(row: &Row) -> Result<KnownPhone, PinError> {
    let approval: Option<&[u8]> = row.try_get(1)?;
    Ok(KnownPhone {
        phone_key: hash(row.try_get(0)?)?,
        approval_key: approval.map(hash).transpose()?,
        device: word(row.try_get(2)?)?,
        since: row.try_get::<_, At>(3)?.0,
        first: row.try_get(4)?,
    })
}

/// Notes a phone as known. A phone that had ended begins anew.
pub(crate) async fn note(tx: &Tx<'_>, party: &PartyId, phone: &KnownPhone) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.known_phone \
             (party_id, phone_key, approval_key, device_id, since, first) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (party_id, phone_key) DO UPDATE SET \
             approval_key = EXCLUDED.approval_key, device_id = EXCLUDED.device_id, \
             since = EXCLUDED.since, first = EXCLUDED.first, ended_at = NULL",
        )
        .await?;
    let approval = phone
        .approval_key
        .as_ref()
        .map(|key| key.as_bytes().as_slice());
    tx.execute(
        &statement,
        &[
            &party.write(),
            &phone.phone_key.as_bytes().as_slice(),
            &approval,
            &phone.device.as_str(),
            &At(phone.since),
            &phone.first,
        ],
    )
    .await?;
    Ok(())
}

/// Ends a phone. A phone that is not known, or has ended, stays as it is.
pub(crate) async fn end(
    tx: &Tx<'_>,
    party: &PartyId,
    phone_key: Hash,
    now: Instant,
) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached(
            "UPDATE pin.known_phone SET ended_at = $3 \
             WHERE party_id = $1 AND phone_key = $2 AND ended_at IS NULL",
        )
        .await?;
    let key = phone_key.as_bytes().as_slice();
    tx.execute(&statement, &[&party.write(), &key, &At(now)])
        .await?;
    Ok(())
}

/// A person who had money before the first PIN, with the guardian of a child.
pub(crate) struct Expected {
    pub(crate) guardian: Option<PartyId>,
}

pub(crate) async fn expected(tx: &Tx<'_>, party: &PartyId) -> Result<Option<Expected>, PinError> {
    let statement = tx
        .prepare_cached("SELECT guardian_id::text FROM pin.expected WHERE party_id = $1")
        .await?;
    let Some(row) = tx.query_opt(&statement, &[&party.write()]).await? else {
        return Ok(None);
    };
    let guardian: Option<&str> = row.try_get(0)?;
    Ok(Some(Expected {
        guardian: guardian.map(word).transpose()?,
    }))
}

/// Enters a person. The first entry stays: nobody loses a guardian by a second one.
pub(crate) async fn expect(
    tx: &Tx<'_>,
    party: &PartyId,
    guardian: Option<&PartyId>,
    now: Instant,
) -> Result<bool, PinError> {
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.expected (party_id, guardian_id, since) VALUES ($1, $2, $3) \
             ON CONFLICT (party_id) DO NOTHING",
        )
        .await?;
    let guardian = guardian.map(PartyId::write);
    let entered = tx
        .execute(&statement, &[&party.write(), &guardian, &At(now)])
        .await?;
    Ok(entered == 1)
}

/// Whether one of these proofs has counted before.
pub(crate) async fn is_used(tx: &Tx<'_>, proofs: &[Hash]) -> Result<bool, PinError> {
    let statement = tx
        .prepare_cached("SELECT EXISTS (SELECT FROM pin.used_proof WHERE hash = ANY($1))")
        .await?;
    let hashes: Vec<&[u8]> = proofs
        .iter()
        .map(|proof| proof.as_bytes().as_slice())
        .collect();
    Ok(tx.query_one(&statement, &[&hashes]).await?.try_get(0)?)
}

/// Enters proofs as used. One that was used before is refused, also when two calls bring it at
/// the same moment.
pub(crate) async fn use_up(
    tx: &Tx<'_>,
    party: &PartyId,
    proofs: &[Hash],
    now: Instant,
) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached("INSERT INTO pin.used_proof (hash, party_id, used_at) VALUES ($1, $2, $3)")
        .await?;
    for proof in proofs {
        let proof = proof.as_bytes().as_slice();
        tx.execute(&statement, &[&proof, &party.write(), &At(now)])
            .await
            .map_err(|error| match error.code() {
                Some(&SqlState::UNIQUE_VIOLATION) => PinError::ProofInvalid,
                _ => error.into(),
            })?;
    }
    Ok(())
}
