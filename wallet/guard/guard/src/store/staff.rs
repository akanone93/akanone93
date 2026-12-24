// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The list of staff keys in the database. It is only added to, and what has ended is marked.

use proofs::{Date, Word as _};
use tokio_postgres::GenericClient;
use tokio_postgres::types::ToSql;

use super::{Fault, instant, millis, rows, run};
use crate::staff::{Assigned, Credential, Right, StaffList};

fn date(text: &str) -> Result<Date, Fault> {
    Date::read(text).map_err(|_| Fault)
}

fn words(right: &Right) -> (&'static str, &str) {
    match right {
        Right::Permission(name) => ("permission", name),
        Right::Group(name) => ("group", name),
    }
}

/// The whole list, each part in the order in which it was entered.
pub(crate) async fn load<C: GenericClient>(client: &C) -> Result<StaffList, Fault> {
    let mut list = StaffList::default();
    let query = "SELECT staff, credential, public_key, first_day, last_day, acts_from, ended, \
                 by_ceremony FROM guard.staff_credential ORDER BY n";
    for row in rows(client, query, &[]).await? {
        list.credentials.push(Credential {
            staff: row.try_get(0)?,
            id: row.try_get(1)?,
            public: row.try_get(2)?,
            first_day: date(row.try_get(3)?)?,
            last_day: date(row.try_get(4)?)?,
            acts_from: instant(row.try_get(5)?)?,
            ended: row.try_get(6)?,
            by_ceremony: row.try_get(7)?,
        });
    }
    let query = "SELECT staff, kind, name, first_day, last_day, acts_from, ended \
                 FROM guard.staff_assigned ORDER BY n";
    for row in rows(client, query, &[]).await? {
        let name: String = row.try_get(2)?;
        let right = match row.try_get(1)? {
            "permission" => Right::Permission(name),
            "group" => Right::Group(name),
            _ => return Err(Fault),
        };
        list.assigned.push(Assigned {
            staff: row.try_get(0)?,
            right,
            first_day: date(row.try_get(3)?)?,
            last_day: date(row.try_get(4)?)?,
            acts_from: instant(row.try_get(5)?)?,
            ended: row.try_get(6)?,
        });
    }
    for row in rows(client, "SELECT staff FROM guard.staff_gone", &[]).await? {
        list.gone.insert(row.try_get(0)?);
    }
    Ok(list)
}

/// Writes what `after` holds more than `before`. Entries are only appended or marked as ended.
pub(crate) async fn save<C: GenericClient>(
    client: &C,
    before: &StaffList,
    after: &StaffList,
) -> Result<(), Fault> {
    for (place, key) in after.credentials.iter().enumerate() {
        match before.credentials.get(place) {
            None => insert_key(client, key).await?,
            Some(old) if key.ended && !old.ended => {
                let query = "UPDATE guard.staff_credential SET ended = true WHERE credential = $1";
                run(client, query, &[&key.id]).await?;
            }
            Some(_) => {}
        }
    }
    for (place, entry) in after.assigned.iter().enumerate() {
        let (kind, name) = words(&entry.right);
        match before.assigned.get(place) {
            None => {
                let query = "INSERT INTO guard.staff_assigned (staff, kind, name, first_day, \
                             last_day, acts_from, ended) VALUES ($1, $2, $3, $4, $5, $6, $7)";
                let values: [&(dyn ToSql + Sync); 7] = [
                    &entry.staff,
                    &kind,
                    &name,
                    &entry.first_day.write(),
                    &entry.last_day.write(),
                    &millis(entry.acts_from)?,
                    &entry.ended,
                ];
                run(client, query, &values).await?;
            }
            Some(old) if entry.ended && !old.ended => {
                let query = "UPDATE guard.staff_assigned SET ended = true \
                             WHERE staff = $1 AND kind = $2 AND name = $3 AND NOT ended";
                run(client, query, &[&entry.staff, &kind, &name]).await?;
            }
            Some(_) => {}
        }
    }
    for staff in after.gone.difference(&before.gone) {
        let query = "INSERT INTO guard.staff_gone (staff) VALUES ($1)";
        run(client, query, &[staff]).await?;
    }
    Ok(())
}

async fn insert_key<C: GenericClient>(client: &C, key: &Credential) -> Result<(), Fault> {
    let query = "INSERT INTO guard.staff_credential (credential, staff, public_key, first_day, \
                 last_day, acts_from, by_ceremony, ended) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)";
    let values: [&(dyn ToSql + Sync); 8] = [
        &key.id,
        &key.staff,
        &key.public,
        &key.first_day.write(),
        &key.last_day.write(),
        &millis(key.acts_from)?,
        &key.by_ceremony,
        &key.ended,
    ];
    run(client, query, &values).await?;
    Ok(())
}
