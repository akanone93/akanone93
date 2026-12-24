// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The snapshot in memory (CFG-110 to 112). A program reads from it without a query, takes a
//! newer one without a restart, and keeps the last valid one when a newer one cannot be used.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use kit_db::{Context, DbError, RowId};
use kit_money::Currency;

use crate::checks::{self, Documents};
use crate::json;
use crate::queries::{Foreign, InForce, Newest};
use crate::values::{Effective, Pack};

/// `config.pollInterval`: how often a program calls [`Reader::refresh`] when no event arrives.
pub const POLL_INTERVAL: Duration = Duration::from_secs(5);

/// The rules of movements by movement type.
pub type Rulebook = BTreeMap<String, Vec<(Currency, movement::Rules)>>;

/// Makes the rules of movements from the documents. The owners of those documents give it.
pub trait Compile: Send + Sync {
    /// The rules of a set of documents, or the place that cannot be read.
    ///
    /// # Errors
    /// The kind, name and path of the fault.
    fn compile(&self, documents: &Documents) -> Result<Rulebook, String>;
}

/// Why a snapshot was not taken. The one before stays in force.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// No release has been active yet.
    #[error("there is no snapshot")]
    Missing,
    /// A document fails a check.
    #[error("the check {check} fails at {place}")]
    Invalid {
        /// The check.
        check: &'static str,
        /// Kind, name and path.
        place: String,
    },
    /// The database did not do the work.
    #[error("the database did not do the work")]
    Database(#[from] DbError),
}

/// A stored document with its version.
#[derive(Clone, Debug)]
pub struct Stored {
    /// The version.
    pub id: RowId,
    /// Its number.
    pub number: i64,
}

/// One snapshot. A request takes it when it begins and uses it to its end (CFG-013).
pub struct Snapshot {
    /// Its number.
    pub number: i64,
    /// The documents.
    pub documents: Documents,
    /// The version of each document.
    pub versions: BTreeMap<(String, String), Stored>,
    movements: Rulebook,
}

/// Holds the snapshot of a program.
pub struct Reader {
    pack: Pack,
    compile: Arc<dyn Compile>,
    current: RwLock<Arc<Snapshot>>,
}

fn invalid(check: &'static str, place: String) -> LoadError {
    LoadError::Invalid { check, place }
}

async fn newest(ctx: &mut Context) -> Result<i64, DbError> {
    ctx.read(async |rx| Ok(rx.optional::<Newest>(()).await?.map_or(0, |(n,)| n)))
        .await
}

async fn load(
    ctx: &mut Context,
    number: i64,
    compile: &dyn Compile,
) -> Result<Snapshot, LoadError> {
    let foreign = ctx
        .read(async |rx| Ok::<_, DbError>(rx.optional::<Foreign>(()).await?.map_or(0, |(n,)| n)))
        .await?;
    if foreign > 0 {
        return Err(invalid("package", "release.cell".to_owned()));
    }
    let rows = ctx
        .read(async |rx| rx.all::<InForce>((number,)).await)
        .await?;
    let mut documents = Documents::new();
    let mut versions = BTreeMap::new();
    for (kind, name, version, content, _, id) in rows {
        let value = json::parse(&content);
        let value = value.ok_or_else(|| invalid("form", format!("{kind}.{name}")))?;
        versions.insert(
            (kind.clone(), name.clone()),
            Stored {
                id,
                number: version,
            },
        );
        documents.insert((kind, name), value);
    }
    if let Some(finding) = checks::unusable(&documents) {
        return Err(invalid(finding.code, finding.place));
    }
    let movements = compile
        .compile(&documents)
        .map_err(|place| invalid("movement_rules", place))?;
    Ok(Snapshot {
        number,
        documents,
        versions,
        movements,
    })
}

impl Reader {
    /// Loads the snapshot in force. A program without a valid one does not serve (CFG-112).
    ///
    /// # Errors
    /// `Missing`, the document and check that fail, or the database.
    pub async fn start(
        ctx: &mut Context,
        pack: Pack,
        compile: Arc<dyn Compile>,
    ) -> Result<Self, LoadError> {
        let number = newest(ctx).await?;
        if number == 0 {
            return Err(LoadError::Missing);
        }
        let snapshot = load(ctx, number, compile.as_ref()).await?;
        let current = RwLock::new(Arc::new(snapshot));
        Ok(Self {
            pack,
            compile,
            current,
        })
    }

    /// Takes a newer snapshot if there is one and says whether it did. After an error the
    /// caller alerts and calls again.
    ///
    /// # Errors
    /// As [`Reader::start`]; the snapshot in memory stays.
    pub async fn refresh(&self, ctx: &mut Context) -> Result<bool, LoadError> {
        let number = newest(ctx).await?;
        if number <= self.snapshot().number {
            return Ok(false);
        }
        let next = Arc::new(load(ctx, number, self.compile.as_ref()).await?);
        let mut current = self.current.write().unwrap_or_else(PoisonError::into_inner);
        // Another call may have been faster; an older one never comes back.
        let newer = next.number > current.number;
        if newer {
            *current = next;
        }
        Ok(newer)
    }

    /// The snapshot in force in this program. It costs no query.
    #[must_use]
    pub fn snapshot(&self) -> Arc<Snapshot> {
        let current = self.current.read().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&current)
    }

    /// The country pack.
    #[must_use]
    pub const fn pack(&self) -> &Pack {
        &self.pack
    }

    /// The value of a key on a day, `YYYY-MM-DD`; nothing for an unknown key or one that no
    /// level sets.
    #[must_use]
    pub fn effective(&self, key: &str, product: Option<&str>, day: &str) -> Option<Effective> {
        checks::effective(key, product, day, &self.pack, &self.snapshot().documents)
    }
}

impl movement::Configuration for Reader {
    fn rules(&self, movement_type: &str, currency: Currency) -> Option<movement::Rules> {
        let snapshot = self.snapshot();
        let of_type = snapshot.movements.get(movement_type)?;
        let found = of_type.iter().find(|(c, _)| *c == currency);
        found.map(|(_, rules)| rules.clone())
    }
}
