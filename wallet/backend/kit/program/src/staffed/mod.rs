// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rights of staff as this part knows them itself (STF-020): the keys of the lists of the
//! key ceremony, and the assignments of `staff.WatchLists` that pass the check of each entry.
//! Both are kept in the own table; what is not there counts for nothing. Until two persons have
//! held a right of access administration by assignments, the persons of a ceremony hold it
//! (STF-060).

mod acts;
mod change;
mod check;
#[cfg(test)]
mod tests;

pub use acts::{Asks, Signers};
pub(crate) use acts::{alone, classes};
pub use change::Change as SignedChange;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use kit_contract::Code;
use kit_db::{Cause, Database, DbError, Owner, RowId};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{Clock as _, StaffId, SystemClock, SystemRandom};
use kit_request::Home;
use proofs::{
    Algorithm, CellId, Expected, Instant, Key, Keys as CustodianKeys, StaffKeys, Statement, Text,
    Tolerance, Word as _,
};
use serde_json::Value;

use crate::lists::Giver;
use crate::part::{context, hex};
use check::{ADMINISTERS, Keys, Site, Stated, administers, passes, person, stated};

/// The two rights of access administration, the only ones that a ceremony gives.
const ACCESS_RIGHTS: [&str; 2] = ["wallet.staff.administer", ADMINISTERS];
/// How often the lists are asked. An ended right acts within 5 s (STF-003).
const EVERY: Duration = Duration::from_secs(1);
/// `staff.listAge`: with older lists only reading goes on (STF-025).
const LIST_AGE_MS: u64 = 10 * 60 * 1000;
/// How often the time of the last answer is kept although nothing has changed.
const KEEP_EVERY_MS: u64 = 30 * 1000;
/// Who signs the statements of a key ceremony, and for whom.
const ISSUER: &str = "custodians";
const AUDIENCE: &str = "staff";

kit_db::shared_queries! {
    list = staff_checks;
    read ReadKeys = "queries/staff_keys.sql": () -> (Vec<u8>, RowId, Vec<u8>);
    read ReadRights = "queries/staff_rights.sql": () -> (RowId, RowId, Vec<String>, bool, bool, bool, bool);
    read ReadState = "queries/staff_state.sql": () -> (i64, i64, Option<Vec<u8>>, i64);
    write KeepState = "queries/keep_staff_state.sql": (i64, i64, Option<&'a [u8]>, i64) -> ();
    write AddKey = "queries/add_staff_key.sql":
        (&'a [u8], RowId, &'a [u8], &'a str, &'a str, bool) -> ();
    write AddRight = "queries/add_staff_right.sql":
        (RowId, RowId, &'a [&'a str], &'a str, &'a str, bool) -> ();
    write KeepHeld = "queries/keep_held_right.sql": (RowId, &'a [&'a str], bool) -> ();
    write NarrowRight = "queries/narrow_staff_right.sql":
        (RowId, RowId, &'a [&'a str], bool) -> ();
}

/// One assignment of the own table.
struct Right {
    person: RowId,
    rights: Vec<String>,
    ended: bool,
    counts: bool,
    term: Term,
}

/// Where today lies in the days of an assignment.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Term {
    /// Its first day has not come.
    Coming,
    Begun,
    /// Its last day is over.
    Over,
}

/// What the own table holds.
#[derive(Default)]
struct Book {
    keys: Keys,
    rights: BTreeMap<RowId, Right>,
    version: i64,
    ceremony: (i64, Option<Vec<u8>>),
    /// Where staff sign.
    site: Site,
    /// When an owner last answered; nothing before the first list.
    as_of: Option<u64>,
}

impl Book {
    fn administrators(&self) -> BTreeSet<RowId> {
        self.rights
            .values()
            .filter(|right| right.counts && administers(&right.rights))
            .map(|right| right.person)
            .collect()
    }

    /// Whether a person of a ceremony, with a live key, has this right of access
    /// administration without an assignment: while fewer than two persons have held it by one,
    /// ended ones counted, and never whoever has lost it (STF-060). Every key of the book is one
    /// of a ceremony, and `keys` holds the live ones.
    fn stands_in(&self, who: RowId, right: &str, keys: &Keys) -> bool {
        let held = || {
            let all = self.rights.values();
            all.filter(|entry| entry.rights.iter().any(|one| one == right))
        };
        let holders: BTreeSet<RowId> = held()
            .filter(|entry| entry.term != Term::Coming)
            .map(|entry| entry.person)
            .collect();
        ACCESS_RIGHTS.contains(&right)
            && keys.values().any(|(person, _)| *person == who)
            && holders.len() < 2
            && !held().any(|entry| entry.person == who && (entry.ended || entry.term == Term::Over))
    }

    /// What a person may do by assignments and by a ceremony.
    fn permissions(&self, who: RowId) -> BTreeSet<&str> {
        let rights = self.rights.values();
        let own = rights.filter(|right| right.counts && right.person == who);
        let ceremony = ACCESS_RIGHTS
            .into_iter()
            .filter(|right| self.stands_in(who, right, &self.keys));
        own.flat_map(|right| right.rights.iter().map(String::as_str))
            .chain(ceremony)
            .collect()
    }
}

/// A change of the own table.
enum Change {
    Key {
        credential: Vec<u8>,
        person: RowId,
        public: Vec<u8>,
        days: (String, String),
        ended: bool,
    },
    Add(Stated),
    Narrow(Stated),
}

/// What the installation gave this program to check the lists with.
#[derive(Default)]
struct Trust {
    site: Site,
    custodians: Option<CustodianKeys>,
    /// The statements of the key ceremony, in their order, each with its two signatures.
    ceremony: Vec<(String, String)>,
}

/// Where a person of the staff works, as `staff` tells it beside the assignments that have
/// passed. No right follows from it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// The roles that count today.
    pub roles: BTreeSet<String>,
    /// The branch or team; nothing for a person without a role.
    pub unit: Option<String>,
}

/// The places of the persons whose assignments count in this book.
fn places(book: &Book, answer: &Value) -> BTreeMap<RowId, Place> {
    let entries = answer.get("assignments").and_then(Value::as_array);
    let mut found: BTreeMap<RowId, Place> = BTreeMap::new();
    for entry in entries.map_or(&[][..], Vec::as_slice) {
        let Some(stated) = stated(entry) else {
            continue;
        };
        let held = book.rights.get(&stated.assignment);
        if !held.is_some_and(|held| held.counts && held.person == stated.person) {
            continue;
        }
        let text = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_owned);
        let place = found.entry(stated.person).or_default();
        place.unit = text(entry.get("unit")).or(place.unit.take());
        place.roles.extend(text(
            entry.get("assignment").and_then(|one| one.get("roleCode")),
        ));
    }
    found
}

/// The rights of staff of one program.
pub struct StaffRights {
    home: Home,
    folder: PathBuf,
    held: Mutex<Arc<Book>>,
    places: Mutex<BTreeMap<RowId, Place>>,
}

fn lines(folder: &Path, name: &str) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(folder.join(name)).unwrap_or_default();
    let pairs = text.lines().filter_map(|line| line.split_once(' '));
    pairs.map(|(a, b)| (a.to_owned(), b.to_owned())).collect()
}

/// The files `site`, `custodians` (lines `<name> <64 hex of Ed25519>`) and `staff-keys` (lines of
/// two statements) of the folder of keys. What is missing lets nothing pass.
fn trust(home: Home, folder: &Path) -> Trust {
    let site = lines(folder, "site");
    let one = |name: &str| {
        let found = site.iter().find(|(word, _)| word == name);
        found.map_or_else(String::new, |(_, value)| value.clone())
    };
    let custodian = |(name, public): &(String, String)| {
        let cell = CellId::read(&home.cell.to_string()).ok()?;
        let name = Text::read(name).ok()?;
        let issuer = Text::read(ISSUER).ok()?;
        let public = hex(public)?;
        Key::new::<StaffKeys>(name, Algorithm::EdDsa, issuer, cell, home.env, &public).ok()
    };
    let custodians: Option<Vec<Key>> = lines(folder, "custodians").iter().map(custodian).collect();
    Trust {
        site: Site {
            relying_party: one("relying-party"),
            portal: one("portal"),
            console: one("console"),
        },
        custodians: custodians.and_then(|keys| CustodianKeys::new(keys).ok()),
        ceremony: lines(folder, "staff-keys"),
    }
}

/// The keys of the next list of a ceremony, with its number and hash, if both custodians have
/// signed it and it follows the last one.
fn next_list(
    home: Home,
    trust: &Trust,
    (number, before): &(i64, Option<Vec<u8>>),
    now: u64,
) -> Option<(i64, Vec<u8>, Vec<Change>)> {
    let cell = CellId::read(&home.cell.to_string()).ok()?;
    let expected = Expected {
        issuer: ISSUER,
        audience: AUDIENCE,
        cell: &cell,
        env: home.env,
        now: Instant::from_millis(now).ok()?,
        tolerance: Tolerance::default(),
    };
    let custodians = trust.custodians.as_ref()?;
    trust.ceremony.iter().find_map(|(first, second)| {
        let second = Statement::received(second.clone());
        let list = Statement::received(first.clone())
            .verify_both::<StaffKeys>(&second, &expected, custodians)
            .ok()?;
        let usage = list.entry().entered();
        let list = list.use_once(usage).ok()?;
        let n = i64::try_from(list.body().n).ok()?;
        let said = list.body().before.map(|hash| hash.as_bytes().to_vec());
        if n != number.checked_add(1)? || said != *before {
            return None;
        }
        let keys = list.body().keys.iter().map(|key| {
            Some(Change::Key {
                credential: key.credential().to_vec(),
                person: person(&key.staff().write())?,
                public: key.public().to_vec(),
                days: (key.first_day().write(), key.last_day().write()),
                ended: false,
            })
        });
        let hash = list.payload_hash().as_bytes().to_vec();
        Some((n, hash, keys.collect::<Option<_>>()?))
    })
}

/// A key that an entry names as ended. Nothing else of a key entry counts: keys come from the
/// list of a ceremony alone.
fn ended_key(entry: &Value) -> Option<Change> {
    let ended = entry.get("ended").and_then(Value::as_bool) == Some(true);
    let bytes = |name: &str| kit_request::from_base64(entry.get(name)?.as_str()?);
    ended.then_some(())?;
    Some(Change::Key {
        credential: bytes("credentialId")?,
        person: person(entry.get("personId")?.as_str()?)?,
        public: bytes("publicKey")?,
        days: ("1970-01-01".to_owned(), "1970-01-01".to_owned()),
        ended: true,
    })
}

/// What an answer changes: ends and narrowings at once, new assignments that pass the check.
fn changes(book: &Book, trust: &Trust, answer: &Value, now: u64) -> Vec<Change> {
    let entries = |name: &str| {
        let list = answer.get(name).and_then(Value::as_array);
        list.map_or(&[][..], Vec::as_slice)
    };
    let mut found: Vec<Change> = entries("keys").iter().filter_map(ended_key).collect();
    let mut keys = book.keys.clone();
    for change in &found {
        if let Change::Key { credential, .. } = change {
            keys.remove(credential);
        }
    }
    let mut administrators = book.administrators();
    let listed = keys.values().map(|(person, _)| *person);
    administrators.extend(listed.filter(|who| book.stands_in(*who, ADMINISTERS, &keys)));
    let mut waiting = Vec::new();
    for entry in entries("assignments") {
        let Some(stated) = stated(entry) else {
            continue;
        };
        match book.rights.get(&stated.assignment) {
            Some(held) => {
                let narrower = held.rights.iter().any(|r| !stated.rights.contains(r));
                if !held.ended && (stated.ended || narrower) {
                    if held.counts && administers(&held.rights) {
                        administrators.remove(&held.person);
                    }
                    found.push(Change::Narrow(stated));
                }
            }
            None if stated.ended => found.push(Change::Narrow(stated)),
            None => waiting.push((entry, stated)),
        }
    }
    for (entry, stated) in waiting {
        if passes(entry, &stated, (&trust.site, &keys), &administrators, now) {
            found.push(Change::Add(stated));
        }
    }
    found
}

/// The number of an answer; nothing for one that goes back, and then nothing of the answer
/// counts.
fn version_of(answer: &Value, at_least: i64) -> Option<i64> {
    let version = answer.get("version")?;
    let version = match version.as_str() {
        Some(text) => text.parse().ok()?,
        None => version.as_i64()?,
    };
    (version >= at_least).then_some(version)
}

impl StaffRights {
    /// The rights of this program, with the files of this folder of keys.
    #[must_use]
    pub fn new(home: Home, folder: &Path) -> Self {
        Self {
            home,
            folder: folder.to_owned(),
            held: Mutex::default(),
            places: Mutex::default(),
        }
    }

    fn book(&self) -> Arc<Book> {
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.clone()
    }

    /// Where a person works, from the own copy of the lists: `staff` is not asked. Nothing if
    /// the lists are older than `staff.listAge`; a person without a role has an empty place.
    #[must_use]
    pub fn place(&self, who: StaffId) -> Option<Place> {
        let now = u64::try_from(SystemClock.now().unix_millis()).ok()?;
        let as_of = self.book().as_of?;
        let fresh = now.saturating_sub(as_of) <= LIST_AGE_MS;
        let places = self.places.lock().unwrap_or_else(PoisonError::into_inner);
        let place = places.get(&RowId::new(who.to_bytes()));
        // Until the first answer since the start nobody's place is known.
        (fresh && !places.is_empty()).then(|| place.cloned().unwrap_or_default())
    }

    /// The permissions that a person has now, for what is shown to others: nothing is decided
    /// about a call of this person by them.
    #[must_use]
    pub fn held_by(&self, who: StaffId) -> Vec<Code> {
        let now = u64::try_from(SystemClock.now().unix_millis()).unwrap_or(u64::MAX);
        self.permissions(&who.to_string(), false, now)
    }

    /// The permissions of a person now. Without a list there are none, and with a list older
    /// than `staff.listAge` there are some only for `reads`.
    pub(crate) fn permissions(&self, who: &str, reads: bool, now: u64) -> Vec<Code> {
        let (book, Some(who)) = (self.book(), person(who)) else {
            return Vec::new();
        };
        let fresh = book
            .as_of
            .is_some_and(|as_of| now.saturating_sub(as_of) <= LIST_AGE_MS);
        if book.as_of.is_none() || !(fresh || reads) {
            return Vec::new();
        }
        book.permissions(who)
            .into_iter()
            .filter_map(|right| Code::parse(right).ok())
            .collect()
    }

    /// Reads the own table again.
    async fn read<M: Owner>(&self, database: &Database) -> Option<()> {
        let mut ctx = context(database, &SystemRandom, "program")?;
        let (keys, rights, state) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let keys = rx.all::<ReadKeys<M>>(()).await?;
                    let rights = rx.all::<ReadRights<M>>(()).await?;
                    let state = rx.optional::<ReadState<M>>(()).await?;
                    Ok::<_, DbError>((keys, rights, state))
                })
            })
            .await
            .ok()?;
        let mut book = Book {
            site: trust(self.home, &self.folder).site,
            ..Book::default()
        };
        for (credential, person, public) in keys {
            book.keys.insert(credential, (person, public));
        }
        for (id, person, rights, ended, counts, begun, over) in rights {
            let right = Right {
                person,
                rights,
                ended,
                counts,
                term: match (begun, over) {
                    (_, true) => Term::Over,
                    (true, false) => Term::Begun,
                    (false, false) => Term::Coming,
                },
            };
            book.rights.insert(id, right);
        }
        if let Some((version, n, hash, as_of)) = state {
            book.version = version;
            book.ceremony = (n, hash);
            book.as_of = u64::try_from(as_of).ok().filter(|at| *at > 0);
        }
        *self.held.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(book);
        Some(())
    }

    /// Writes changes and state in one transaction.
    async fn keep<M: Owner>(
        &self,
        (database, boundaries): (&Database, &Boundaries),
        changes: Vec<Change>,
        (version, ceremony, as_of): (i64, (i64, Option<Vec<u8>>), i64),
    ) -> Option<()> {
        let changes = Arc::new(changes);
        let mut ctx = context(database, &SystemRandom, "program")?;
        boundaries.step_boundary(Boundary::new("program.Staff", "keep", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("kit.KeepStaff"), |tx| {
            let (changes, ceremony) = (changes.clone(), ceremony.clone());
            Box::pin(async move {
                for change in changes.iter() {
                    match change {
                        Change::Key {
                            credential,
                            person,
                            public,
                            days,
                            ended,
                        } => {
                            let params = (
                                credential.as_slice(),
                                *person,
                                public.as_slice(),
                                days.0.as_str(),
                                days.1.as_str(),
                                *ended,
                            );
                            tx.run::<AddKey<M>>(params).await?;
                        }
                        Change::Add(one) => {
                            let rights: Vec<&str> = one.rights.iter().map(String::as_str).collect();
                            let params = (
                                one.assignment,
                                one.person,
                                rights.as_slice(),
                                one.from.as_str(),
                                one.until.as_str(),
                                one.scoped,
                            );
                            tx.run::<AddRight<M>>(params).await?;
                        }
                        Change::Narrow(one) => {
                            let rights: Vec<&str> = one.rights.iter().map(String::as_str).collect();
                            let held = (one.assignment, rights.as_slice(), one.ended);
                            tx.run::<KeepHeld<M>>(held).await?;
                            let params = (one.assignment, one.person, rights.as_slice(), one.ended);
                            tx.run::<NarrowRight<M>>(params).await?;
                        }
                    }
                }
                let hash = ceremony.1.as_deref();
                tx.run::<KeepState<M>>((version, ceremony.0, hash, as_of))
                    .await
                    .map(drop)
            })
        })
        .await
        .ok()
    }

    /// One turn: the next list of a ceremony, then what the owner gives.
    pub(crate) async fn round<M: Owner>(
        &self,
        (database, boundaries): (&Database, &Boundaries),
        giver: &dyn Giver,
    ) -> Option<()> {
        let trust = trust(self.home, &self.folder);
        self.read::<M>(database).await?;
        let now = u64::try_from(SystemClock.now().unix_millis()).ok()?;
        let book = self.book();
        let kept = i64::try_from(book.as_of.unwrap_or(0)).ok()?;
        if let Some((n, hash, keys)) = next_list(self.home, &trust, &book.ceremony, now) {
            let state = (book.version, (n, Some(hash)), kept);
            self.keep::<M>((database, boundaries), keys, state).await?;
            self.read::<M>(database).await?;
        }
        let book = self.book();
        boundaries.step_boundary(Boundary::new("program.Staff", "ask", Moment::BeforeSending));
        let answer: Value = serde_json::from_slice(&giver.rights().await?).ok()?;
        let version = version_of(&answer, book.version)?;
        let found = changes(&book, &trust, &answer, now);
        let old = book
            .as_of
            .is_none_or(|as_of| now.saturating_sub(as_of) >= KEEP_EVERY_MS);
        if !found.is_empty() || version != book.version || old {
            let state = (version, book.ceremony.clone(), i64::try_from(now).ok()?);
            drop(book);
            self.keep::<M>((database, boundaries), found, state).await?;
            self.read::<M>(database).await?;
        }
        let found = places(&self.book(), &answer);
        *self.places.lock().unwrap_or_else(PoisonError::into_inner) = found;
        Some(())
    }

    /// Runs until the task is dropped. An owner that does not answer changes nothing.
    pub(crate) async fn follow<M: Owner>(
        &self,
        database: Database,
        boundaries: Boundaries,
        giver: Arc<dyn Giver>,
    ) {
        loop {
            self.round::<M>((&database, &boundaries), giver.as_ref())
                .await;
            tokio::time::sleep(EVERY).await;
        }
    }
}
