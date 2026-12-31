// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The snapshot in memory (CFG-110 to 112). A program reads from it without a query, takes a
//! newer one without a restart, and keeps the last valid one when a newer one cannot be used.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use kit_db::{Context, DbError, RowId};
use kit_ids::{Clock, Instant};
use kit_money::Currency;

use crate::ConfigInstitutionState;
use crate::checks::{self, Documents};
use crate::institution::state_of;
use crate::maintenance::NoticeRow;
use crate::queries::{
    ChainIds, Foreign, Institution, Newest, Notices, Sealed, SealedMembers, Signatures,
    SwitchSignatures, SwitchStates,
};
use crate::sealed::{Release, releases};
use crate::sign::Trust;
use crate::switched::Switchboard;
use crate::values::{Effective, Pack};

/// `config.pollInterval`: how often a program calls [`Reader::refresh`] when no event arrives.
pub const POLL_INTERVAL: Duration = Duration::from_secs(5);

/// A program that could not load the newest snapshot for this long is not ready (CFG-012).
pub const STALE_AFTER: Duration = Duration::from_secs(10);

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
    /// A release does not carry what a part demands (`WLT-1569`). The earlier snapshot stays
    /// in force and the caller signals the watch.
    #[error("the release {release} is refused: {why}")]
    Unsigned {
        /// The release.
        release: String,
        /// Which check.
        why: &'static str,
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
    held: Option<(Pack, Pack)>,
    compile: Arc<dyn Compile>,
    clock: Arc<dyn Clock>,
    trust: Arc<dyn Trust>,
    switches: RwLock<Switchboard>,
    pub(crate) notices: RwLock<Vec<NoticeRow>>,
    pub(crate) institution: RwLock<Option<(ConfigInstitutionState, Vec<String>)>>,
    current: RwLock<Arc<Snapshot>>,
    country: RwLock<Option<String>>,
    /// When the newest snapshot was last found to be the one in memory.
    loaded: RwLock<Option<Instant>>,
}

fn invalid(check: &'static str, place: String) -> LoadError {
    LoadError::Invalid { check, place }
}

async fn newest(ctx: &mut Context) -> Result<i64, DbError> {
    ctx.read(async |rx| Ok(rx.optional::<Newest>(()).await?.map_or(0, |(n,)| n)))
        .await
}

async fn chain(ctx: &mut Context, after: i64, to: i64) -> Result<Vec<Release>, DbError> {
    ctx.read(async |rx| {
        let ids = rx.all::<ChainIds>((after, to)).await?;
        let ids: Vec<RowId> = ids.into_iter().map(|r| r.0).collect();
        let facts = rx.all::<Sealed>((&ids,)).await?;
        let members = rx.all::<SealedMembers>((&ids,)).await?;
        let signatures = rx.all::<Signatures>((&ids,)).await?;
        Ok::<_, DbError>(releases(facts, members, signatures))
    })
    .await
}

/// The documents after the releases that follow `held`, each taken only after its own checks.
pub(crate) fn apply(
    held: &Snapshot,
    found: &[Release],
    trust: &dyn Trust,
) -> Result<Snapshot, LoadError> {
    let mut documents = held.documents.clone();
    let mut versions = held.versions.clone();
    let mut number = held.number;
    for release in found {
        let id = kit_ids::ConfigVersionId::from_bytes(*release.id.as_bytes())
            .map_or_else(|_| String::new(), |id| id.to_string());
        let refused = |why| LoadError::Unsigned {
            release: id.clone(),
            why,
        };
        if release.number != number.checked_add(1) {
            return Err(refused("number"));
        }
        let numbers = versions
            .iter()
            .map(|(k, v): (&(String, String), &Stored)| (k.clone(), v.number))
            .collect();
        let changed = release
            .accept(&id, trust, &documents, &numbers)
            .map_err(refused)?;
        for (member, (version, _)) in release.members.iter().zip(&release.versions) {
            let stored = Stored {
                id: *version,
                number: member.number,
            };
            versions.insert((member.kind.clone(), member.name.clone()), stored);
        }
        documents.extend(changed);
        number = number.saturating_add(1);
    }
    Ok(Snapshot {
        number,
        documents,
        versions,
        movements: Rulebook::new(),
    })
}

async fn load(
    ctx: &mut Context,
    held: &Snapshot,
    number: i64,
    compile: &dyn Compile,
    trust: &dyn Trust,
) -> Result<Snapshot, LoadError> {
    let foreign = ctx
        .read(async |rx| Ok::<_, DbError>(rx.optional::<Foreign>(()).await?.map_or(0, |(n,)| n)))
        .await?;
    if foreign > 0 {
        return Err(invalid("package", "release.cell".to_owned()));
    }
    let found = chain(ctx, held.number, number).await?;
    let next = apply(held, &found, trust)?;
    if next.number != number {
        return Err(invalid("package", "release.number".to_owned()));
    }
    finish(next, compile)
}

/// The checks of a whole set of documents and its rules of movements.
pub(crate) fn finish(mut next: Snapshot, compile: &dyn Compile) -> Result<Snapshot, LoadError> {
    if let Some(finding) = checks::unusable(&next.documents) {
        return Err(invalid(finding.code, finding.place));
    }
    next.movements = compile
        .compile(&next.documents)
        .map_err(|place| invalid("movement_rules", place))?;
    Ok(next)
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
        clock: Arc<dyn Clock>,
        trust: Arc<dyn Trust>,
    ) -> Result<Self, LoadError> {
        if newest(ctx).await? == 0 {
            return Err(LoadError::Missing);
        }
        let reader = Self::empty(pack, compile, clock, trust);
        match reader.refresh(ctx).await {
            // A refused clearing or release holds back that change only.
            Err(LoadError::Unsigned { .. }) if reader.snapshot().number > 0 => Ok(reader),
            done => done.map(|_| reader),
        }
    }

    /// A reader without a snapshot, for the program that makes the first release. It is not
    /// ready, and every value that a level of the institution would set is nothing.
    #[must_use]
    pub fn empty(
        pack: Pack,
        compile: Arc<dyn Compile>,
        clock: Arc<dyn Clock>,
        trust: Arc<dyn Trust>,
    ) -> Self {
        let snapshot = Snapshot {
            number: 0,
            documents: Documents::new(),
            versions: BTreeMap::new(),
            movements: Rulebook::new(),
        };
        Self {
            pack,
            held: None,
            compile,
            clock,
            trust,
            switches: RwLock::new(Switchboard::default()),
            notices: RwLock::new(Vec::new()),
            institution: RwLock::new(None),
            current: RwLock::new(Arc::new(snapshot)),
            country: RwLock::new(None),
            loaded: RwLock::new(None),
        }
    }

    pub(crate) fn fresh(&self) {
        let mut loaded = self.loaded.write().unwrap_or_else(PoisonError::into_inner);
        *loaded = Some(self.clock.now());
    }

    /// Whether the program may serve requests that change state: it holds a snapshot and has
    /// found it to be the newest within [`STALE_AFTER`]. A clock that went back says no.
    #[must_use]
    pub fn ready(&self) -> bool {
        let loaded: Option<Instant> = *self.loaded.read().unwrap_or_else(PoisonError::into_inner);
        let limit = i64::try_from(STALE_AFTER.as_millis()).unwrap_or(0);
        let now = self.clock.now().unix_millis();
        let fresh = loaded.is_some_and(|at| {
            let age = now.checked_sub(at.unix_millis());
            age.is_some_and(|age| (0..=limit).contains(&age))
        });
        fresh && self.snapshot().number > 0
    }

    /// Takes a newer snapshot if there is one and says whether it did. After an error the
    /// caller alerts and calls again.
    ///
    /// # Errors
    /// As [`Reader::start`]; the snapshot in memory stays. `Unsigned` also where the clearing
    /// of a switch is refused: that feature stays off and all else is taken.
    pub async fn refresh(&self, ctx: &mut Context) -> Result<bool, LoadError> {
        // The emergency switch is read at every call, also when no release is new (CFG-044).
        let refused = self.read_switches(ctx).await?;
        self.read_standing(ctx).await?;
        let number = newest(ctx).await?;
        let held = self.snapshot();
        let mut taken = false;
        if number > held.number {
            taken = self.take(ctx, &held, number).await?;
        } else if number == held.number {
            // A database with an older number never makes this program ready again.
            self.fresh();
        }
        match refused {
            Some(feature) => Err(LoadError::Unsigned {
                release: format!("feature {feature}"),
                why: "switch",
            }),
            None => Ok(taken),
        }
    }

    /// The first feature whose clearing this program refuses.
    async fn read_switches(&self, ctx: &mut Context) -> Result<Option<String>, DbError> {
        let (states, signatures) = ctx
            .read(async |rx| {
                let states = rx.all::<SwitchStates>(()).await?;
                Ok::<_, DbError>((states, rx.all::<SwitchSignatures>(()).await?))
            })
            .await?;
        let mut switches = self
            .switches
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        Ok(switches.take_in(self.trust.as_ref(), states, signatures))
    }

    /// Notices and the state of the institution act at once, not with a release.
    async fn read_standing(&self, ctx: &mut Context) -> Result<(), DbError> {
        let (notices, institution) = ctx
            .read(async |rx| {
                let notices = rx.all::<Notices>(()).await?;
                Ok::<_, DbError>((notices, rx.optional::<Institution>(()).await?))
            })
            .await?;
        let country = institution.as_ref().map(|row| row.3.clone());
        *self.country.write().unwrap_or_else(PoisonError::into_inner) = country;
        let institution = institution.and_then(|row| Some((state_of(&row.5)?, row.6)));
        *self.notices.write().unwrap_or_else(PoisonError::into_inner) = notices;
        *self
            .institution
            .write()
            .unwrap_or_else(PoisonError::into_inner) = institution;
        Ok(())
    }

    async fn take(
        &self,
        ctx: &mut Context,
        held: &Snapshot,
        number: i64,
    ) -> Result<bool, LoadError> {
        let (compile, trust) = (self.compile.as_ref(), self.trust.as_ref());
        let next = load(ctx, held, number, compile, trust).await;
        // A refused release is no newer snapshot: the one in force stays in force.
        if matches!(next, Err(LoadError::Unsigned { .. })) && held.number > 0 {
            self.fresh();
        }
        let newer = self.adopt(next?);
        self.fresh();
        Ok(newer)
    }

    /// Puts a checked snapshot in force and says whether it did.
    pub(crate) fn adopt(&self, next: Snapshot) -> bool {
        let mut current = self.current.write().unwrap_or_else(PoisonError::into_inner);
        // Another call may have been faster; an older one never comes back.
        let newer = next.number > current.number;
        if newer {
            *current = Arc::new(next);
        }
        newer
    }

    /// The compiler of rules of this program.
    pub(crate) fn compiler(&self) -> &dyn Compile {
        self.compile.as_ref()
    }

    /// Takes switches that came over the wire, by the rules of the stored ones.
    pub(crate) fn take_switches(
        &self,
        states: Vec<crate::switched::StateRow>,
        signatures: Vec<crate::switched::SignatureRow>,
    ) -> Option<String> {
        let mut switches = self
            .switches
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        switches.take_in(self.trust.as_ref(), states, signatures)
    }

    /// Whether the emergency switch holds a feature off.
    #[must_use]
    pub fn switched_off(&self, feature: &str) -> bool {
        let switches = self.switches.read().unwrap_or_else(PoisonError::into_inner);
        switches.off(feature)
    }

    /// What this program trusts.
    #[must_use]
    pub fn trust(&self) -> &dyn Trust {
        self.trust.as_ref()
    }

    /// The snapshot in force in this program. It costs no query.
    #[must_use]
    pub fn snapshot(&self) -> Arc<Snapshot> {
        let current = self.current.read().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&current)
    }

    /// Until the institution names the version of the new pack in its document, the bounds of
    /// the earlier one hold as well (CFG-062).
    #[must_use]
    pub fn with_previous(mut self, previous: &Pack) -> Self {
        self.held = Some((previous.clone(), self.pack.held_to(previous)));
        self
    }

    /// The country pack that counts.
    #[must_use]
    pub fn pack(&self) -> &Pack {
        let Some((_, held)) = &self.held else {
            return &self.pack;
        };
        let snapshot = self.snapshot();
        let moved = snapshot.documents.iter().any(|((kind, _), d)| {
            let version = d.get("packVersion").and_then(serde_json::Value::as_str);
            kind == "institution" && version == Some(&self.pack.version)
        });
        if moved { &self.pack } else { held }
    }

    /// The country of the institution, as last read.
    pub(crate) fn country(&self) -> Option<String> {
        let country = self.country.read().unwrap_or_else(PoisonError::into_inner);
        country.clone()
    }

    /// The day of the clock of this program, `YYYY-MM-DD`.
    pub(crate) fn today(&self) -> String {
        self.clock.now().to_string().chars().take(10).collect()
    }

    /// The earlier pack and the newer one, where this program holds both.
    pub(crate) fn packs(&self) -> Option<(&Pack, &Pack)> {
        let (previous, _) = self.held.as_ref()?;
        Some((previous, &self.pack))
    }

    /// The value of a key on a day, `YYYY-MM-DD`; nothing for an unknown key or one that no
    /// level sets.
    #[must_use]
    pub fn effective(&self, key: &str, product: Option<&str>, day: &str) -> Option<Effective> {
        checks::effective(key, product, day, self.pack(), &self.snapshot().documents)
    }
}

impl movement::Configuration for Reader {
    fn rules(&self, movement_type: &str, currency: Currency) -> Option<movement::Rules> {
        let snapshot = self.snapshot();
        let of_type = snapshot.movements.get(movement_type)?;
        let found = of_type.iter().find(|(c, _)| *c == currency);
        found.map(|(_, rules)| rules.clone())
    }

    /// From the document `calendar` in the time zone of the institution.
    fn execution_day(
        &self,
        network: &str,
        _: Currency,
        now: kit_ids::Instant,
    ) -> Option<movement::ExecutionDay> {
        let snapshot = self.snapshot();
        let mut calendars = snapshot
            .documents
            .iter()
            .filter(|((kind, _), _)| kind == "calendar");
        // With two of them nobody can say which one counts.
        let ((_, calendar), None) = (calendars.next()?, calendars.next()) else {
            return None;
        };
        let day = now.to_string();
        let day = day.get(..10)?;
        let zone = self.pack().on("calendar.timeZone", day)?;
        let crate::values::Setting::Code(zone) = &zone.value else {
            return None;
        };
        let zone = kit_ids::BusinessZone::of_pack(zone).ok()?;
        let rest = crate::calendar::Rest::of(self.pack(), &snapshot.documents, day)?;
        crate::calendar::execution_day(&rest.within(calendar), &zone, network, now)
    }

    fn submit_wait_ms(&self) -> u64 {
        let snapshot = self.snapshot();
        let all = snapshot.movements.values().flatten();
        all.map(|(_, rules)| rules.submit_wait_ms)
            .min()
            .unwrap_or(0)
    }
}
