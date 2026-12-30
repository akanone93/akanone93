// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The own copies of the signed lists. A row is written only after its signatures were checked.

use proofs::{Algorithm, Hash, Instant, PartyId, ServiceLevel, StaffId, Text, Word as _};

use super::{At, ODD_ROW, Tx, word};
use crate::PinError;
use crate::settings::Settings;

/// The key of a person of the staff, with the rights that it may use here.
#[derive(Clone)]
pub(crate) struct StaffKey {
    pub(crate) credential: Text,
    pub(crate) staff: StaffId,
    pub(crate) public: [u8; 65],
    pub(crate) rights: Vec<String>,
    pub(crate) from: Instant,
    pub(crate) until: Instant,
}

/// A key of a connector program.
#[derive(Clone)]
pub(crate) struct ConnectorKey {
    pub(crate) kid: Text,
    pub(crate) alg: Algorithm,
    pub(crate) issuer: Text,
    pub(crate) public: Vec<u8>,
}

/// Notes the entry with this content. False if it was taken before.
pub(crate) async fn note(
    tx: &Tx<'_>,
    content: Hash,
    list: &str,
    now: Instant,
) -> Result<bool, PinError> {
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.entry (hash, list, applied_at) VALUES ($1, $2, $3) \
             ON CONFLICT (hash) DO NOTHING",
        )
        .await?;
    let hash = content.as_bytes().as_slice();
    Ok(tx.execute(&statement, &[&hash, &list, &At(now)]).await? == 1)
}

/// The key of this credential, if it may be used now.
pub(crate) async fn staff_key(
    tx: &Tx<'_>,
    credential: &Text,
    now: Instant,
) -> Result<Option<StaffKey>, PinError> {
    let statement = tx
        .prepare_cached(
            "SELECT credential, staff_id::text, public, rights, valid_from, valid_until \
             FROM pin.staff_key WHERE credential = $1 AND ended_at IS NULL \
             AND valid_from <= $2 AND valid_until > $2",
        )
        .await?;
    let row = tx
        .query_opt(&statement, &[&credential.as_str(), &At(now)])
        .await?;
    let read = |row: tokio_postgres::Row| {
        let public: &[u8] = row.try_get(2)?;
        Ok(StaffKey {
            credential: word(row.try_get(0)?)?,
            staff: word(row.try_get(1)?)?,
            public: public.try_into().map_err(|_| ODD_ROW)?,
            rights: row.try_get(3)?,
            from: row.try_get::<_, At>(4)?.0,
            until: row.try_get::<_, At>(5)?.0,
        })
    };
    row.map(read).transpose()
}

/// Every right that the list has ever named for this person; none for one it has never held.
pub(crate) async fn rights_of(
    tx: &Tx<'_>,
    staff: &StaffId,
) -> Result<Option<Vec<String>>, PinError> {
    let statement = tx
        .prepare_cached(
            "SELECT rights FROM pin.staff_key WHERE staff_id = $1 \
             ORDER BY ended_at IS NOT NULL, valid_from DESC LIMIT 1",
        )
        .await?;
    let row = tx.query_opt(&statement, &[&staff.write()]).await?;
    Ok(row.map(|row| row.try_get(0)).transpose()?)
}

/// Adds a key. A credential that the list has held before is refused.
/// Number and payload hash of the list of a key ceremony that was taken last.
pub(crate) async fn last_key_list(tx: &Tx<'_>) -> Result<Option<(u64, Hash)>, PinError> {
    let statement = tx
        .prepare_cached("SELECT n, payload_hash FROM pin.staff_list ORDER BY n DESC LIMIT 1")
        .await?;
    let read = |row: tokio_postgres::Row| {
        let number = u64::try_from(row.try_get::<_, i64>(0)?).map_err(|_| ODD_ROW)?;
        let hash: &[u8] = row.try_get(1)?;
        Ok((
            number,
            Hash::from(<[u8; 32]>::try_from(hash).map_err(|_| ODD_ROW)?),
        ))
    };
    let row = tx.query_opt(&statement, &[]).await?;
    row.map(read).transpose()
}

/// Notes that a list of a key ceremony was taken.
pub(crate) async fn add_key_list(tx: &Tx<'_>, number: u64, payload: Hash) -> Result<(), PinError> {
    let statement = tx
        .prepare_cached("INSERT INTO pin.staff_list (n, payload_hash) VALUES ($1, $2)")
        .await?;
    let number = i64::try_from(number).map_err(|_| PinError::ProofInvalid)?;
    let payload = payload.as_bytes().as_slice();
    tx.execute(&statement, &[&number, &payload]).await?;
    Ok(())
}

pub(crate) async fn add_staff_key(tx: &Tx<'_>, key: &StaffKey) -> Result<bool, PinError> {
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.staff_key \
             (credential, staff_id, public, rights, valid_from, valid_until) \
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (credential) DO NOTHING",
        )
        .await?;
    let added = tx
        .execute(
            &statement,
            &[
                &key.credential.as_str(),
                &key.staff.write(),
                &key.public.as_slice(),
                &key.rights,
                &At(key.from),
                &At(key.until),
            ],
        )
        .await?;
    Ok(added == 1)
}

/// Adds a confirmer. A key that the list has held before is refused.
pub(crate) async fn add_confirmer(
    tx: &Tx<'_>,
    approval_key: Hash,
    party: &PartyId,
) -> Result<bool, PinError> {
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.confirmer (approval_key, party_id) VALUES ($1, $2) \
             ON CONFLICT (approval_key) DO NOTHING",
        )
        .await?;
    let key = approval_key.as_bytes().as_slice();
    Ok(tx.execute(&statement, &[&key, &party.write()]).await? == 1)
}

/// Adds a key of a connector program. A name or a key that the list has held is refused.
pub(crate) async fn add_connector_key(tx: &Tx<'_>, key: &ConnectorKey) -> Result<bool, PinError> {
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.connector_key (kid, alg, issuer, public) VALUES ($1, $2, $3, $4) \
             ON CONFLICT DO NOTHING",
        )
        .await?;
    let added = tx
        .execute(
            &statement,
            &[
                &key.kid.as_str(),
                &key.alg.write(),
                &key.issuer.as_str(),
                &key.public,
            ],
        )
        .await?;
    Ok(added == 1)
}

/// The keys of connector programs that may be used now: neither ended nor stopped.
pub(crate) async fn connector_keys(
    tx: &Tx<'_>,
    now: Instant,
) -> Result<Vec<ConnectorKey>, PinError> {
    let statement = tx
        .prepare_cached(
            "SELECT kid, alg, issuer, public FROM pin.connector_key WHERE ended_at IS NULL \
             ORDER BY kid LIMIT 200",
        )
        .await?;
    let read = |row: &tokio_postgres::Row| {
        Ok::<_, PinError>(ConnectorKey {
            kid: word(row.try_get(0)?)?,
            alg: word(row.try_get(1)?)?,
            issuer: word(row.try_get(2)?)?,
            public: row.try_get(3)?,
        })
    };
    let mut usable = Vec::new();
    for row in &tx.query(&statement, &[]).await? {
        let key = read(row)?;
        let scopes = [
            format!("key:{}", key.kid.as_str()),
            format!("connector:{}", key.issuer.as_str()),
        ];
        if !is_stopped(tx, &scopes, now).await? {
            usable.push(key);
        }
    }
    Ok(usable)
}

/// Which list a row stands in.
#[derive(Clone, Copy)]
pub(crate) enum Ending<'a> {
    StaffKey(&'a Text),
    Confirmer(Hash),
    ConnectorKey(&'a Text),
}

/// Ends a row for good. False if it is not there or has ended.
pub(crate) async fn end(tx: &Tx<'_>, ending: Ending<'_>, now: Instant) -> Result<bool, PinError> {
    let now = At(now);
    let ended = match ending {
        Ending::StaffKey(credential) => {
            let statement = tx
                .prepare_cached(
                    "UPDATE pin.staff_key SET ended_at = $2 \
                     WHERE credential = $1 AND ended_at IS NULL",
                )
                .await?;
            tx.execute(&statement, &[&credential.as_str(), &now])
                .await?
        }
        Ending::Confirmer(key) => {
            let statement = tx
                .prepare_cached(
                    "UPDATE pin.confirmer SET ended_at = $2 \
                     WHERE approval_key = $1 AND ended_at IS NULL",
                )
                .await?;
            let key = key.as_bytes().as_slice();
            tx.execute(&statement, &[&key, &now]).await?
        }
        Ending::ConnectorKey(kid) => {
            let statement = tx
                .prepare_cached(
                    "UPDATE pin.connector_key SET ended_at = $2 \
                     WHERE kid = $1 AND ended_at IS NULL",
                )
                .await?;
            tx.execute(&statement, &[&kid.as_str(), &now]).await?
        }
    };
    Ok(ended == 1)
}

/// The settings in force: the delivered values with the latest version of each signed one.
pub(crate) async fn settings(tx: &Tx<'_>) -> Result<Settings, PinError> {
    let statement = tx
        .prepare_cached(
            "SELECT DISTINCT ON (name) name, value FROM pin.setting \
             ORDER BY name, version DESC LIMIT 100",
        )
        .await?;
    let mut settings = Settings::default();
    for row in tx.query(&statement, &[]).await? {
        let (name, value): (&str, Vec<String>) = (row.try_get(0)?, row.try_get(1)?);
        settings.set(name, &value).map_err(|_| ODD_ROW)?;
    }
    Ok(settings)
}

/// Stores a version of a setting. False if this or a later version is there.
pub(crate) async fn add_setting(
    tx: &Tx<'_>,
    name: &str,
    version: u64,
    value: &[String],
    now: Instant,
) -> Result<bool, PinError> {
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.setting (name, version, value, applied_at) SELECT $1, $2, $3, $4 \
             WHERE NOT EXISTS (SELECT FROM pin.setting WHERE name = $1 AND version >= $2)",
        )
        .await?;
    let version = i64::try_from(version).map_err(|_| PinError::ProofInvalid)?;
    let added = tx
        .execute(&statement, &[&name, &version, &value, &At(now)])
        .await?;
    Ok(added == 1)
}

/// A stop order as it was checked.
pub(crate) struct Order<'a> {
    pub(crate) id: &'a str,
    pub(crate) number: u64,
    pub(crate) action: String,
    pub(crate) scope: String,
    pub(crate) level: Option<ServiceLevel>,
    pub(crate) until: Option<Instant>,
}

/// Stores an order. False if one with this name or number is there.
pub(crate) async fn add_stop(tx: &Tx<'_>, order: &Order<'_>) -> Result<bool, PinError> {
    let statement = tx
        .prepare_cached(
            "INSERT INTO pin.stop (stop_id, number, action, scope, level, until) \
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
        )
        .await?;
    let number = i64::try_from(order.number).map_err(|_| PinError::ProofInvalid)?;
    let added = tx
        .execute(
            &statement,
            &[
                &order.id,
                &number,
                &order.action,
                &order.scope,
                &order.level.map(|level| level.write()),
                &order.until.map(At),
            ],
        )
        .await?;
    Ok(added == 1)
}

/// Whether an order stops one of these scopes now. Only a later lift of the same scope, or its
/// own end, ends a stop.
pub(crate) async fn is_stopped(
    tx: &Tx<'_>,
    scopes: &[String],
    now: Instant,
) -> Result<bool, PinError> {
    let statement = tx
        .prepare_cached(
            "SELECT EXISTS (SELECT FROM pin.stop WHERE scope = ANY($1) AND action = 'stop' \
             AND (until IS NULL OR until > $2) AND NOT EXISTS (SELECT FROM pin.stop AS later \
             WHERE later.scope = stop.scope AND later.action = 'lift' \
             AND later.number > stop.number))",
        )
        .await?;
    let row = tx.query_one(&statement, &[&scopes, &At(now)]).await?;
    Ok(row.try_get(0)?)
}

/// The strictest service level of the orders for the cell since the last lift, which names a
/// level as well.
pub(crate) async fn level(tx: &Tx<'_>, now: Instant) -> Result<ServiceLevel, PinError> {
    let statement = tx
        .prepare_cached(
            "SELECT level FROM pin.stop WHERE scope = 'cell' \
             AND (action = 'lift' OR until IS NULL OR until > $1) \
             AND number >= (SELECT coalesce(max(number), 0) FROM pin.stop \
             WHERE scope = 'cell' AND action = 'lift')",
        )
        .await?;
    let mut strictest = ServiceLevel::Normal;
    for row in tx.query(&statement, &[&At(now)]).await? {
        let level = word(row.try_get(0)?)?;
        if strictness(level) > strictness(strictest) {
            strictest = level;
        }
    }
    Ok(strictest)
}

const fn strictness(level: ServiceLevel) -> u8 {
    match level {
        ServiceLevel::Normal => 0,
        ServiceLevel::Tightened => 1,
        ServiceLevel::Safe => 2,
        ServiceLevel::ReadOnly => 3,
        ServiceLevel::Closed => 4,
    }
}
