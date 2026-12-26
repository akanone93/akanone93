// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The safety console: the watch's own copy of the staff key list, sign-in with a security key,
//! and what a signed-in person may see and sign (SAF-064 to 066). Nothing here asks the cell.

use aws_lc_rs::rand::{SecureRandom as _, SystemRandom};
use proofs::Hash;
use tokio_postgres::Client;
use tokio_postgres::types::ToSql;
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault};

use crate::assertion::{self, Assertion, Site};
use crate::verdict::Unseal;
use crate::{ShownChange, StaffKeys, Watch, db};

/// How long a challenge can be answered, and how long a session lasts, in ms.
const CHALLENGE_LIFE: i64 = 120_000;
const SESSION_LIFE: i64 = 900_000;
/// From this age on the console shows how old its copy is.
const SHOWN_AGE: i64 = 86_400_000;

/// One entry of the staff key list.
pub enum Staffed {
    /// A security key of a person, with the public point of P-256 and the time it counts.
    Key {
        /// The credential ID.
        credential: Vec<u8>,
        /// The person.
        staff: String,
        /// The public key.
        public: Vec<u8>,
        /// First and last moment, in ms.
        valid: (i64, i64),
    },
    /// A right of a person: `group:safety`, `group:guard` or `op:<operation>` for the right that
    /// approves an operation of class `S3` or `S4`.
    Right {
        /// The ID of the assignment.
        id: String,
        /// The person.
        staff: String,
        /// The right.
        name: String,
    },
    /// The end of a key.
    KeyEnd(Vec<u8>),
    /// The end of an assignment.
    RightEnd(String),
    /// The end of a person.
    PersonEnd(String),
}

/// The copy of the staff key list. An implementation hands over only entries whose signatures it
/// has checked; how old they are does not matter (SAF-065).
pub trait StaffList {
    /// The entries, and when the newest of them was made, in ms.
    ///
    /// # Errors
    /// [`Fault`]; then nothing is copied.
    fn checked(&self) -> Result<(Vec<Staffed>, u64), Fault>;
}

/// A page of the console.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    /// State, findings, stops, recovery, drills, reports.
    Watch,
    /// The policy of the guard.
    Policy,
    /// The exits.
    Exits,
    /// Changes of the classes `S3` and `S4`.
    SecondLook,
}

/// A signed-in person. Holds the secret of the session and prints nothing of it.
pub struct SignedIn {
    /// The secret that every later call shows.
    pub token: [u8; 32],
    /// The age of the copy of the list in ms, from 24 h on.
    pub list_age: Option<u64>,
}

struct Person {
    staff: String,
    rights: Vec<String>,
}

impl Person {
    fn has(&self, right: &str) -> bool {
        self.rights.iter().any(|r| r == right)
    }

    fn approves(&self, op: &str) -> bool {
        self.rights
            .iter()
            .any(|r| r.strip_prefix("op:") == Some(op))
    }

    fn opens(&self, page: Page) -> bool {
        self.has("group:safety")
            || match page {
                Page::Watch => false,
                Page::Policy | Page::Exits => self.has("group:guard"),
                Page::SecondLook => {
                    self.has("group:guard") || self.rights.iter().any(|r| r.starts_with("op:"))
                }
            }
    }
}

/// Whether the key still counts: not ended, of a person not ended, within its time, not under a
/// standing stop and not of a person who has touched a decoy.
const KEY: &str = "SELECT k.staff, k.public FROM watch.console_key k \
    WHERE k.credential = $1 AND NOT k.ended AND k.public IS NOT NULL \
    AND $2 BETWEEN k.first_ms AND k.last_ms \
    AND NOT EXISTS (SELECT 1 FROM watch.console_person_ended p WHERE p.staff = k.staff) \
    AND NOT EXISTS (SELECT 1 FROM watch.finding f WHERE f.kind = 'decoy_touched' \
        AND f.subject = 'staff:' || k.staff) \
    AND NOT EXISTS (SELECT 1 FROM watch.stop_order s WHERE s.action = 'stop' \
        AND s.scope = 'key:' || translate(replace(encode(k.credential, 'base64'), E'\\n', ''), '+/=', '-_') \
        AND NOT EXISTS (SELECT 1 FROM watch.stop_order l WHERE l.action = 'lift' AND l.of_n = s.n)) ";
const RIGHTS: &str = "SELECT name FROM watch.console_right \
    WHERE staff = $1 AND NOT ended AND name IS NOT NULL";

#[expect(
    clippy::disallowed_methods,
    reason = "the watch shares no kit with the cell"
)]
fn random() -> Result<[u8; 32], Fault> {
    let mut bytes = [0; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| Fault::Store)?;
    Ok(bytes)
}

async fn rights(client: &Client, staff: &str) -> Result<Vec<String>, Fault> {
    let rows = client.query(RIGHTS, &[&staff]).await.map_err(db)?;
    Ok(rows.iter().map(|r| r.get(0)).collect())
}

/// The entries as columns. One statement writes them all, so a copy is whole or not there.
#[derive(Default)]
struct Columns<'a> {
    keys: Vec<&'a [u8]>,
    key_staff: Vec<Option<&'a str>>,
    publics: Vec<Option<&'a [u8]>>,
    firsts: Vec<Option<i64>>,
    lasts: Vec<Option<i64>>,
    keys_ended: Vec<bool>,
    rights: Vec<&'a str>,
    right_staff: Vec<Option<&'a str>>,
    names: Vec<Option<&'a str>>,
    rights_ended: Vec<bool>,
    persons: Vec<&'a str>,
}

impl<'a> Columns<'a> {
    fn of(entries: &'a [Staffed]) -> Self {
        let mut all = Self::default();
        for entry in entries {
            match entry {
                Staffed::Key {
                    credential,
                    staff,
                    public,
                    valid,
                } => {
                    all.key(credential, Some((staff, public, *valid)));
                }
                Staffed::KeyEnd(credential) => all.key(credential, None),
                Staffed::Right { id, staff, name } => all.right(id, Some((staff, name))),
                Staffed::RightEnd(id) => all.right(id, None),
                Staffed::PersonEnd(staff) => all.persons.push(staff),
            }
        }
        all
    }

    /// A key, or without its content the end of one.
    fn key(&mut self, credential: &'a [u8], new: Option<(&'a str, &'a [u8], (i64, i64))>) {
        self.keys.push(credential);
        self.key_staff.push(new.map(|n| n.0));
        self.publics.push(new.map(|n| n.1));
        self.firsts.push(new.map(|n| n.2.0));
        self.lasts.push(new.map(|n| n.2.1));
        self.keys_ended.push(new.is_none());
    }

    fn right(&mut self, id: &'a str, new: Option<(&'a str, &'a str)>) {
        self.rights.push(id);
        self.right_staff.push(new.map(|n| n.0));
        self.names.push(new.map(|n| n.1));
        self.rights_ended.push(new.is_none());
    }
}

const COPY: &str = "WITH k AS (INSERT INTO watch.console_key (credential, staff, public, first_ms, last_ms, ended) \
    SELECT c, max(s), max(p), max(f), max(l), bool_or(e) \
    FROM unnest($1::bytea[], $2::text[], $3::bytea[], $4::bigint[], $5::bigint[], $6::boolean[]) t(c, s, p, f, l, e) \
    GROUP BY c ON CONFLICT (credential) DO UPDATE SET ended = console_key.ended OR excluded.ended), \
    r AS (INSERT INTO watch.console_right (id, staff, name, ended) \
    SELECT i, max(s), max(n), bool_or(e) \
    FROM unnest($7::text[], $8::text[], $9::text[], $10::boolean[]) t(i, s, n, e) \
    GROUP BY i ON CONFLICT (id) DO UPDATE SET ended = console_right.ended OR excluded.ended), \
    p AS (INSERT INTO watch.console_person_ended SELECT * FROM unnest($11::text[]) ON CONFLICT DO NOTHING) \
    UPDATE watch.counter SET n = greatest(n, $12) WHERE name = 'staff_copy_ms'";

/// Spends the counter and opens the session in one statement: a counter that does not rise is a
/// copy of the key, also between two sign-ins at once.
const OPEN: &str = "WITH used AS (UPDATE watch.console_key SET counter = $2 WHERE credential = $1 \
    AND NOT ended AND (counter < $2 OR (counter = 0 AND $2 = 0)) RETURNING credential) \
    INSERT INTO watch.console_session SELECT $3, $4, credential, $5 FROM used";

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    async fn clock(&self) -> Result<i64, Fault> {
        i64::try_from(self.now().await?).map_err(|_| Fault::Form)
    }

    /// Takes a copy of the staff key list, all entries or none. An entry that is there changes
    /// nothing, and what has ended does not return with any copy (SAF-065).
    ///
    /// # Errors
    /// [`Fault`] of the list or the store.
    pub async fn copy_staff(&self, list: &impl StaffList) -> Result<(), Fault> {
        let (entries, made) = list.checked()?;
        let made = i64::try_from(made).map_err(|_| Fault::Form)?;
        // A time of the future would hide the age.
        let made = made.min(self.clock().await?);
        let all = Columns::of(&entries);
        let values: [&(dyn ToSql + Sync); 12] = [
            &all.keys,
            &all.key_staff,
            &all.publics,
            &all.firsts,
            &all.lasts,
            &all.keys_ended,
            &all.rights,
            &all.right_staff,
            &all.names,
            &all.rights_ended,
            &all.persons,
            &made,
        ];
        let client = self.db.lock().await;
        client.execute(COPY, &values).await.map(drop).map_err(db)
    }

    /// `watch.BeginSignIn`: a new challenge that can be answered once within 2 min.
    ///
    /// # Errors
    /// [`Fault::Store`].
    pub async fn begin_sign_in(&self) -> Result<[u8; 32], Fault> {
        let now = self.clock().await?;
        let challenge = random()?;
        let until = now.checked_add(CHALLENGE_LIFE).ok_or(Fault::Form)?;
        let client = self.db.lock().await;
        let old = "DELETE FROM watch.console_challenge WHERE expires_ms <= $1";
        client.execute(old, &[&now]).await.map_err(db)?;
        let sql = "INSERT INTO watch.console_challenge VALUES ($1, $2)";
        client
            .execute(sql, &[&challenge.as_slice(), &until])
            .await
            .map_err(db)?;
        Ok(challenge)
    }

    /// `watch.FinishSignIn`: a session for a person whose key of the copy has signed the
    /// challenge at this site and who may open at least one page.
    ///
    /// # Errors
    /// [`Fault::Signature`] for every refusal: nothing says why.
    pub async fn finish_sign_in(
        &self,
        site: Site<'_>,
        challenge: &[u8; 32],
        answer: &Assertion<'_>,
    ) -> Result<SignedIn, Fault> {
        let now = self.clock().await?;
        let client = self.db.lock().await;
        // The challenge is spent whatever follows.
        let spend = "DELETE FROM watch.console_challenge WHERE challenge = $1 AND expires_ms > $2";
        let used_up = client
            .execute(spend, &[&challenge.as_slice(), &now])
            .await
            .map_err(db)?;
        let named = assertion::challenged(answer.client_data, site.origin);
        if used_up != 1 || !named.is_some_and(|n| assertion::names(&n, challenge)) {
            return Err(Fault::Signature);
        }
        let row = client.query_opt(KEY, &[&answer.credential, &now]).await;
        let row = row.map_err(db)?.ok_or(Fault::Signature)?;
        let (staff, public): (String, Vec<u8>) = (row.get(0), row.get(1));
        let counter = assertion::verified(answer, site.id, &public).ok_or(Fault::Signature)?;
        let person = Person {
            rights: rights(&client, &staff).await?,
            staff,
        };
        if !person.opens(Page::SecondLook) {
            return Err(Fault::Signature);
        }
        let token = random()?;
        let until = now.checked_add(SESSION_LIFE).ok_or(Fault::Form)?;
        let old = "DELETE FROM watch.console_session WHERE expires_ms <= $1";
        client.execute(old, &[&now]).await.map_err(db)?;
        let hash = Hash::of(&token);
        let values: [&(dyn ToSql + Sync); 5] = [
            &answer.credential,
            &i64::from(counter),
            &hash.as_bytes().as_slice(),
            &person.staff,
            &until,
        ];
        if client.execute(OPEN, &values).await.map_err(db)? != 1 {
            return Err(Fault::Signature);
        }
        let made = "SELECT n FROM watch.counter WHERE name = 'staff_copy_ms'";
        let made: i64 = client.query_one(made, &[]).await.map_err(db)?.get(0);
        let age = now.saturating_sub(made);
        let list_age = (age >= SHOWN_AGE)
            .then(|| u64::try_from(age).ok())
            .flatten();
        Ok(SignedIn { token, list_age })
    }

    /// `watch.EndSession`.
    ///
    /// # Errors
    /// [`Fault::Store`].
    pub async fn end_session(&self, token: &[u8; 32]) -> Result<(), Fault> {
        let sql = "DELETE FROM watch.console_session WHERE token = $1";
        let hash = Hash::of(token);
        let client = self.db.lock().await;
        client
            .execute(sql, &[&hash.as_bytes().as_slice()])
            .await
            .map_err(db)?;
        Ok(())
    }

    /// The person of a session, with key and rights as they are now, not as at the sign-in.
    async fn person(&self, token: &[u8; 32]) -> Result<Person, Fault> {
        let now = self.clock().await?;
        let client = self.db.lock().await;
        let sql =
            "SELECT credential FROM watch.console_session WHERE token = $1 AND expires_ms > $2";
        let hash = Hash::of(token);
        let row = client
            .query_opt(sql, &[&hash.as_bytes().as_slice(), &now])
            .await
            .map_err(db)?;
        let credential: Vec<u8> = row.ok_or(Fault::Signature)?.get(0);
        let row = client
            .query_opt(KEY, &[&credential, &now])
            .await
            .map_err(db)?;
        let staff: String = row.ok_or(Fault::Signature)?.get(0);
        let rights = rights(&client, &staff).await?;
        Ok(Person { staff, rights })
    }

    /// Whether this session may open the page (SAF-066).
    ///
    /// # Errors
    /// [`Fault::Signature`] if it may not.
    pub async fn open_page(&self, token: &[u8; 32], page: Page) -> Result<(), Fault> {
        let person = self.person(token).await?;
        if person.opens(page) {
            Ok(())
        } else {
            Err(Fault::Signature)
        }
    }

    /// The change for this person, if the person may see it: the group `safety` all, everybody
    /// else what the own right approves.
    async fn visible(&self, person: &Person, id: &str) -> Result<(), Fault> {
        let sql = "SELECT op FROM watch.change WHERE id = $1::text::uuid";
        let row = self
            .db
            .lock()
            .await
            .query_opt(sql, &[&id])
            .await
            .map_err(db)?;
        let op: String = row.ok_or(Fault::Missing)?.get(0);
        if person.has("group:safety") || person.approves(&op) {
            Ok(())
        } else {
            Err(Fault::Missing)
        }
    }

    /// `watch.ListChanges` of the console.
    ///
    /// # Errors
    /// [`Fault::Signature`] without a session that opens the second look.
    pub async fn console_changes(&self, token: &[u8; 32]) -> Result<Vec<String>, Fault> {
        let person = self.person(token).await?;
        if !person.opens(Page::SecondLook) {
            return Err(Fault::Signature);
        }
        let now = self.clock().await?;
        let all = person.has("group:safety");
        let ops: Vec<&str> = person
            .rights
            .iter()
            .filter_map(|r| r.strip_prefix("op:"))
            .collect();
        let sql = "SELECT id::text FROM watch.change WHERE NOT objected AND expires_ms > $1 \
                   AND ($2 OR op = ANY($3)) ORDER BY seen_at LIMIT 1000";
        let rows = self
            .db
            .lock()
            .await
            .query(sql, &[&now, &all, &ops])
            .await
            .map_err(db)?;
        Ok(rows.iter().map(|r| r.get(0)).collect())
    }

    /// `watch.GetChange` of the console. A change that the person may not see does not exist.
    ///
    /// # Errors
    /// As [`Watch::console_changes`] and [`Watch::shown_change`].
    pub async fn console_change(&self, token: &[u8; 32], id: &str) -> Result<ShownChange, Fault> {
        let person = self.person(token).await?;
        self.visible(&person, id).await?;
        self.shown_change(id).await
    }

    /// `watch.SignChange` and `ObjectChange`: the person of the session, never a name that the
    /// call brings. An approval needs the right of the operation; `safety` alone approves
    /// nothing.
    ///
    /// # Errors
    /// [`Fault::Signature`] without the right, and as [`Watch::give`].
    pub async fn console_give(
        &self,
        token: &[u8; 32],
        id: &str,
        objection: bool,
        signature: &[u8],
        keys: &impl StaffKeys,
    ) -> Result<u64, Fault> {
        let person = self.person(token).await?;
        self.visible(&person, id).await?;
        if !objection {
            let sql = "SELECT op FROM watch.change WHERE id = $1::text::uuid";
            let row = self
                .db
                .lock()
                .await
                .query_one(sql, &[&id])
                .await
                .map_err(db)?;
            if !person.approves(row.get(0)) {
                return Err(Fault::Signature);
            }
        }
        self.give(id, &person.staff, objection, signature, keys)
            .await
    }
}
