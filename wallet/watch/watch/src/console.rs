// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The safety console: the watch's own copy of the staff key list, sign-in with a security key,
//! and what a signed-in person may see and sign (SAF-064 to 066). Nothing here asks the cell.

use aws_lc_rs::rand::{SecureRandom as _, SystemRandom};
use proofs::Hash;
use tokio_postgres::Transaction;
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
const KEY: &str = "SELECT k.staff, k.public, k.counter FROM watch.console_key k \
    WHERE k.credential = $1 AND NOT k.ended AND k.public IS NOT NULL \
    AND $2 BETWEEN k.first_ms AND k.last_ms \
    AND NOT EXISTS (SELECT 1 FROM watch.console_person_ended p WHERE p.staff = k.staff) \
    AND NOT EXISTS (SELECT 1 FROM watch.finding f WHERE f.kind = 'decoy_touched' \
        AND f.subject = 'staff:' || k.staff) \
    AND NOT EXISTS (SELECT 1 FROM watch.stop_order s WHERE s.action = 'stop' \
        AND s.scope = 'key:' || translate(replace(encode(k.credential, 'base64'), E'\\n', ''), '+/=', '-_') \
        AND NOT EXISTS (SELECT 1 FROM watch.stop_order l WHERE l.action = 'lift' AND l.of_n = s.n)) \
    FOR UPDATE OF k";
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

async fn rights(tx: &Transaction<'_>, staff: &str) -> Result<Vec<String>, Fault> {
    let rows = tx.query(RIGHTS, &[&staff]).await.map_err(db)?;
    Ok(rows.iter().map(|r| r.get(0)).collect())
}

async fn copy(tx: &Transaction<'_>, entry: &Staffed) -> Result<(), Fault> {
    let done = match entry {
        Staffed::Key {
            credential,
            staff,
            public,
            valid,
        } => {
            let sql = "INSERT INTO watch.console_key (credential, staff, public, first_ms, last_ms) \
                       VALUES ($1, $2, $3, $4, $5) ON CONFLICT (credential) DO NOTHING";
            tx.execute(sql, &[credential, staff, public, &valid.0, &valid.1])
                .await
        }
        Staffed::Right { id, staff, name } => {
            let sql = "INSERT INTO watch.console_right (id, staff, name) VALUES ($1, $2, $3) \
                       ON CONFLICT (id) DO NOTHING";
            tx.execute(sql, &[id, staff, name]).await
        }
        Staffed::KeyEnd(credential) => {
            let sql = "INSERT INTO watch.console_key (credential, ended) VALUES ($1, true) \
                       ON CONFLICT (credential) DO UPDATE SET ended = true";
            tx.execute(sql, &[credential]).await
        }
        Staffed::RightEnd(id) => {
            let sql = "INSERT INTO watch.console_right (id, ended) VALUES ($1, true) \
                       ON CONFLICT (id) DO UPDATE SET ended = true";
            tx.execute(sql, &[id]).await
        }
        Staffed::PersonEnd(staff) => {
            let sql = "INSERT INTO watch.console_person_ended VALUES ($1) ON CONFLICT DO NOTHING";
            tx.execute(sql, &[staff]).await
        }
    };
    done.map(drop).map_err(db)
}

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
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        for entry in &entries {
            copy(&tx, entry).await?;
        }
        let newest = "UPDATE watch.counter SET n = greatest(n, $1) WHERE name = 'staff_copy_ms'";
        tx.execute(newest, &[&made]).await.map_err(db)?;
        tx.commit().await.map_err(db)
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
        let mut client = self.db.lock().await;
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
        let tx = client.transaction().await.map_err(db)?;
        let row = tx
            .query_opt(KEY, &[&answer.credential, &now])
            .await
            .map_err(db)?;
        let row = row.ok_or(Fault::Signature)?;
        let (staff, public, last): (String, Vec<u8>, i64) = (row.get(0), row.get(1), row.get(2));
        let counter = assertion::verified(answer, site.id, &public).ok_or(Fault::Signature)?;
        let counter = i64::from(counter);
        // A counter that does not rise is a copy of the key.
        if (counter != 0 || last != 0) && counter <= last {
            return Err(Fault::Signature);
        }
        let person = Person {
            rights: rights(&tx, &staff).await?,
            staff,
        };
        if !person.opens(Page::SecondLook) {
            return Err(Fault::Signature);
        }
        let token = random()?;
        let until = now.checked_add(SESSION_LIFE).ok_or(Fault::Form)?;
        let count = "UPDATE watch.console_key SET counter = $2 WHERE credential = $1";
        tx.execute(count, &[&answer.credential, &counter])
            .await
            .map_err(db)?;
        let old = "DELETE FROM watch.console_session WHERE expires_ms <= $1";
        tx.execute(old, &[&now]).await.map_err(db)?;
        let open = "INSERT INTO watch.console_session VALUES ($1, $2, $3, $4)";
        let hash = Hash::of(&token);
        let values: [&(dyn tokio_postgres::types::ToSql + Sync); 4] = [
            &hash.as_bytes().as_slice(),
            &person.staff,
            &answer.credential,
            &until,
        ];
        tx.execute(open, &values).await.map_err(db)?;
        let made = "SELECT n FROM watch.counter WHERE name = 'staff_copy_ms'";
        let made: i64 = tx.query_one(made, &[]).await.map_err(db)?.get(0);
        tx.commit().await.map_err(db)?;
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
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        let sql =
            "SELECT credential FROM watch.console_session WHERE token = $1 AND expires_ms > $2";
        let hash = Hash::of(token);
        let row = tx
            .query_opt(sql, &[&hash.as_bytes().as_slice(), &now])
            .await
            .map_err(db)?;
        let credential: Vec<u8> = row.ok_or(Fault::Signature)?.get(0);
        let row = tx.query_opt(KEY, &[&credential, &now]).await.map_err(db)?;
        let staff: String = row.ok_or(Fault::Signature)?.get(0);
        let rights = rights(&tx, &staff).await?;
        tx.commit().await.map_err(db)?;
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
