// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The database of the service. Every statement of the program stands below this folder, as a
//! fixed text; nothing is put together from values.

pub(crate) mod answer;
pub(crate) mod lists;
pub(crate) mod number;
pub(crate) mod person;
pub(crate) mod phone;
pub(crate) mod recovery;
pub(crate) mod report;

use std::error::Error;
use std::time::Duration;

use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod, Runtime, Transaction};
use proofs::{Hash, Instant, Word};
use tokio_postgres::tls::{MakeTlsConnect, TlsConnect};
use tokio_postgres::types::private::BytesMut;
use tokio_postgres::types::{FromSql, IsNull, ToSql, Type, to_sql_checked};
use tokio_postgres::{Config, Socket};

use crate::{Missing, PinError};

/// The schema, in the order of its files. The owner of the database applies each once; the
/// program itself has no right to.
pub const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_pin", include_str!("../../migrations/0001_pin.sql")),
    (
        "0002_lists",
        include_str!("../../migrations/0002_lists.sql"),
    ),
];

/// Limits of every connection: a statement, a lock and an open transaction each end by
/// themselves.
const LIMITS: &str = "-c statement_timeout=5s -c lock_timeout=3s \
     -c idle_in_transaction_session_timeout=10s -c search_path=";
const WAIT: Duration = Duration::from_secs(3);

/// Connections to the database, at most so many at the same time.
///
/// # Errors
/// [`PinError::NotAvailable`] if the numbers make no pool.
pub fn pool<T>(mut config: Config, tls: T, connections: usize) -> Result<Pool, PinError>
where
    T: MakeTlsConnect<Socket> + Clone + Sync + Send + 'static,
    T::Stream: Sync + Send,
    T::TlsConnect: Sync + Send,
    <T::TlsConnect as TlsConnect<Socket>>::Future: Send,
{
    config.options(LIMITS).application_name("wallet-pin");
    let recycling = ManagerConfig {
        recycling_method: RecyclingMethod::Fast,
    };
    Pool::builder(Manager::from_config(config, tls, recycling))
        .max_size(connections)
        .runtime(Runtime::Tokio1)
        .wait_timeout(Some(WAIT))
        .create_timeout(Some(WAIT))
        .recycle_timeout(Some(WAIT))
        .build()
        .map_err(|_| PinError::NotAvailable(Missing::Database))
}

/// An open transaction. Dropped without a commit, it changes nothing.
pub(crate) type Tx<'a> = Transaction<'a>;

/// A row that does not have the form of the schema.
pub(super) const ODD_ROW: PinError = PinError::NotAvailable(Missing::Database);

/// Reads a word that this program has written.
pub(super) fn word<W: Word>(text: &str) -> Result<W, PinError> {
    W::read(text).map_err(|_| ODD_ROW)
}

pub(super) fn hash(bytes: &[u8]) -> Result<Hash, PinError> {
    <[u8; 32]>::try_from(bytes)
        .map(Hash::from)
        .map_err(|_| ODD_ROW)
}

/// An instant as `timestamptz`: microseconds since the start of 2000.
#[derive(Clone, Copy, Debug)]
pub(super) struct At(pub(super) Instant);

const START_OF_2000: i64 = 946_684_800_000;

impl ToSql for At {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
        let micros = i64::try_from(self.0.as_millis())?
            .checked_sub(START_OF_2000)
            .and_then(|millis| millis.checked_mul(1000))
            .ok_or("an instant out of range")?;
        micros.to_sql(&Type::INT8, out)
    }

    fn accepts(kind: &Type) -> bool {
        *kind == Type::TIMESTAMPTZ
    }

    to_sql_checked!();
}

impl<'a> FromSql<'a> for At {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Sync + Send>> {
        let millis = i64::from_sql(&Type::INT8, raw)?
            .div_euclid(1000)
            .checked_add(START_OF_2000)
            .ok_or("an instant out of range")?;
        Ok(Self(Instant::from_millis(u64::try_from(millis)?)?))
    }

    fn accepts(kind: &Type) -> bool {
        *kind == Type::TIMESTAMPTZ
    }
}

/// One transaction at a time for one person, over all instances.
pub(crate) async fn lock_person(tx: &Tx<'_>, party: &proofs::PartyId) -> Result<(), PinError> {
    let statement = tx.prepare_cached("SELECT pin.lock_person($1)").await?;
    tx.execute(&statement, &[&party.write()]).await?;
    Ok(())
}

/// One call at a time changes the signed lists, over all instances, so that each entry is judged
/// by the lists before it.
pub(crate) async fn lock_lists(tx: &Tx<'_>) -> Result<(), PinError> {
    let statement = tx.prepare_cached("SELECT pin.lock_lists()").await?;
    tx.execute(&statement, &[]).await?;
    Ok(())
}

/// Removes what no longer counts: numbers that have ended, and answers older than the time for
/// which a caller may repeat a call. Returns how many rows went.
pub(crate) async fn clean(tx: &Tx<'_>, now: Instant, answers: Instant) -> Result<u64, PinError> {
    let numbers = tx
        .prepare_cached("DELETE FROM pin.one_time_number WHERE ends_at <= $1")
        .await?;
    let answered = tx
        .prepare_cached(
            // An attempt of the present count stays until the count begins again.
            "DELETE FROM pin.answer AS old WHERE begun_at <= $1 \
             AND NOT ((state = 'counted' OR matched IS FALSE) AND EXISTS (SELECT FROM pin.verifier \
             WHERE party_id = old.party_id AND round = old.round))",
        )
        .await?;
    let numbers = tx.execute(&numbers, &[&At(now)]).await?;
    let answered = tx.execute(&answered, &[&At(answers)]).await?;
    Ok(numbers.saturating_add(answered))
}
