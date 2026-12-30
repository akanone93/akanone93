// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Movements that rest on the confirmation of the paying person, inside and on the way out.

use proofs::{Hash, Language, Release, Text, Word as _};
use tokio_postgres::Transaction;
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault};

use crate::proof::{Confirmed, Facts, PersonKeys, Refused};
use crate::sessions::heard_of;
use crate::verdict::{Movement, Unseal, names, once};
use crate::{Watch, db};

/// How long after its creation a movement may arrive before the end of its confirmation is
/// held against the time of arrival too: the cell writes the time of creation.
const LATE: u64 = 60_000;

/// The watch's copy of the approved releases.
async fn releases(tx: &Transaction<'_>) -> Result<Vec<Release>, Fault> {
    let sql = "SELECT digest, array_agg(language) FROM watch.release_shown GROUP BY digest";
    let mut all = Vec::new();
    for row in tx.query(sql, &[]).await.map_err(db)? {
        let languages: Vec<String> = row.get(1);
        let languages: Result<Vec<_>, _> = languages.iter().map(|l| Language::read(l)).collect();
        all.push(Release {
            digest: Text::read(row.get(0)).map_err(|_| Fault::Form)?,
            languages: languages.map_err(|_| Fault::Form)?,
        });
    }
    Ok(all)
}

/// A destination that the watch knows as no account cannot be checked; one that names another
/// account is a lie.
async fn payee(tx: &Transaction<'_>, m: &Movement, to: &str) -> Result<&'static str, Fault> {
    if names(tx, m, to).await? {
        return Ok("proven");
    }
    let known = "SELECT 1 FROM watch.account_name WHERE hash = $1 LIMIT 1";
    let hash = Hash::of(to.as_bytes());
    let other = tx
        .query_opt(known, &[&hash.as_bytes().as_slice()])
        .await
        .map_err(db)?;
    Ok(if other.is_some() { "false" } else { "unproven" })
}

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    /// The verdict by the confirmation of the paying person. `destination` is that of the
    /// instruction of an outside payment; none inside.
    pub(crate) async fn by_person(
        &self,
        tx: &Transaction<'_>,
        id: &str,
        m: &Movement,
        destination: Option<&str>,
    ) -> Result<&'static str, Fault> {
        let sql = "SELECT sealed FROM watch.proof WHERE movement = $1::text::uuid";
        let Some(row) = tx.query_opt(sql, &[&id]).await.map_err(db)? else {
            return Ok("waiting");
        };
        let sql = "SELECT kind, public FROM watch.person_key WHERE party = $1";
        let keys = tx.query(sql, &[&m.party]).await.map_err(db)?;
        let keys = PersonKeys(keys.iter().map(|k| (k.get(0), k.get(1))).collect());
        let facts = Facts {
            kind: &m.kind,
            party: &m.party,
            currency: &m.currency,
            amount: m.amount,
            total: m.total,
            created_ms: m.created_ms,
            destination,
        };
        let releases = releases(tx).await?;
        let Ok(plain) = self.outside.unseal.open(row.get(0)) else {
            return Ok("false");
        };
        let confirmed = match self.outside.keys.confirmed(&plain, &facts, &keys, releases) {
            Ok(confirmed) => confirmed,
            Err(Refused::False) => return Ok("false"),
            Err(Refused::Unproven) => return Ok("unproven"),
        };
        let Confirmed {
            to,
            reference,
            until_ms,
            ussd_session,
        } = confirmed;
        let late = m.arrived_ms > m.created_ms.saturating_add(LATE) && m.arrived_ms >= until_ms;
        if late {
            return Ok("unproven");
        }
        if let Some(session) = &ussd_session {
            let mark = "UPDATE watch.movement SET ussd = true WHERE id = $1::text::uuid";
            tx.execute(mark, &[&id]).await.map_err(db)?;
            let heard = heard_of(tx, session, m.created_ms).await?;
            if heard != "proven" {
                return Ok(heard);
            }
        }
        if destination.is_none() {
            let fits = payee(tx, m, &to).await?;
            if fits != "proven" {
                return Ok(fits);
            }
        }
        let first = once(tx, &reference, id).await?;
        Ok(if first { "proven" } else { "false" })
    }
}
