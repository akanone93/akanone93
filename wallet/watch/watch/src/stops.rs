// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stop orders: numbered without gaps, signed, confirmed by the parts, and lifted by nobody
//! alone (SAF-030 to SAF-036).

use proofs::{
    Instant, LiftProof, Restrict, Restriction, Scope, ServiceLevel, Stop, StopAction, Text,
    UnprovenLift, Word as _,
};
use tokio_postgres::{Row, Transaction};
use wallet_receiver::{LiftSigned, Served, lift_content};
use wallet_verify::roots::{Signer, Stamp};
use wallet_verify::{Archive, Fault};

use crate::books::Found;
use crate::verdict::Unseal;
use crate::{StaffKeys, Watch, db};

/// How long the signature of a served order can be used: orders are signed when handed out.
const LIFE: u64 = 86_400_000;

/// Who orders a stop.
#[derive(Clone, Copy)]
pub enum By<'a> {
    /// A rule of the watch.
    Software,
    /// A person with the right `wallet.watch.stop`.
    Staff(&'a str),
    /// The person concerned, with the signature of the own phone, checked by the caller.
    Person,
}

impl By<'_> {
    fn word(self) -> String {
        match self {
            Self::Software => "software".into(),
            Self::Staff(id) => format!("staff:{id}"),
            Self::Person => "person".into(),
        }
    }
}

/// Cuts a part off at the network and withdraws its certificate, without its help (SAF-031).
pub trait Network {
    /// Cuts the part off.
    ///
    /// # Errors
    /// [`Fault::Store`] if the network does not answer.
    fn cut_off(&self, part: &str) -> Result<(), Fault>;
}

/// One signature of a lift.
pub struct StaffSigned<'a> {
    /// The staff person.
    pub staff: &'a str,
    /// The signature over `lift <order> <scope> <cell>`.
    pub signature: &'a [u8],
}

/// An order as it is entered; the database gives it the next number.
struct Order<'a> {
    action: &'a str,
    scope: &'a str,
    reason: &'a str,
    by: String,
    restriction: Option<Restriction>,
    level: Option<ServiceLevel>,
    until: Option<u64>,
    lift: Option<(i64, [&'a StaffSigned<'a>; 2])>,
}

const INSERT: &str = "INSERT INTO watch.stop_order (n, action, scope, reason, by, restriction, level, until_ms, \
    of_n, first_signer, first_signature, second_signer, second_signature, statement) \
    VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)";

const SERVE: &str = "SELECT n, action, scope, reason, restriction, level, until_ms, of_n, first_signer, \
    first_signature, second_signer, second_signature FROM watch.stop_order WHERE n > $1 ORDER BY n LIMIT 1000";

const FIND: &str = "INSERT INTO watch.finding (kind, subject) VALUES ($1, $2) \
    ON CONFLICT (kind, subject) DO UPDATE SET handled = false";

/// One writer of orders at a time: the numbers have no gaps.
async fn alone(tx: &Transaction<'_>) -> Result<(), Fault> {
    tx.batch_execute("SELECT pg_advisory_xact_lock(1)")
        .await
        .map_err(db)
}

fn at(ms: u64) -> Result<Instant, Fault> {
    Instant::from_millis(ms).map_err(|_| Fault::Form)
}

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    fn signed_order(&self, body: &Stop, now: u64) -> Result<String, Fault> {
        self.signed_for(&self.outside.stamp, body, now)
    }

    fn signed_for(&self, stamp: &Stamp, body: &Stop, now: u64) -> Result<String, Fault> {
        let id = crate::ids::id("stp_", u128::from(body.n))?;
        let expires = now.checked_add(LIFE).ok_or(Fault::Form)?;
        let times = (at(now)?, at(expires)?);
        stamp.sign(&self.outside.signer, &id, times, body)
    }

    async fn number_and_insert(
        &self,
        tx: &Transaction<'_>,
        order: Order<'_>,
        now: u64,
    ) -> Result<u64, Fault> {
        let next = "SELECT coalesce(max(n), 0) + 1 FROM watch.stop_order";
        let n: i64 = tx.query_one(next, &[]).await.map_err(db)?.get(0);
        let number = u64::try_from(n).map_err(|_| Fault::Form)?;
        let parts = Parts {
            n: number,
            scope: order.scope,
            reason: order.reason,
            restriction: order.restriction,
            level: order.level,
            until: order.until,
        };
        let signed = self.signed_order(&parts.body()?, now)?;
        let restriction = order.restriction.map(|r| r.write());
        let level = order.level.map(|l| l.write());
        let until = order.until.map(i64::try_from).transpose();
        let until = until.map_err(|_| Fault::Form)?;
        let of = order.lift.map(|(of, _)| of);
        let first = order.lift.map(|(_, two)| two[0]);
        let second = order.lift.map(|(_, two)| two[1]);
        let values: [&(dyn tokio_postgres::types::ToSql + Sync); 14] = [
            &n,
            &order.action,
            &order.scope,
            &order.reason,
            &order.by,
            &restriction,
            &level,
            &until,
            &of,
            &first.map(|s| s.staff),
            &first.map(|s| s.signature),
            &second.map(|s| s.staff),
            &second.map(|s| s.signature),
            &signed,
        ];
        tx.execute(INSERT, &values).await.map_err(db)?;
        Ok(number)
    }

    /// Orders a stop. `None`: software has reached `watch.autoStopLimit`, and a finding for
    /// staff stands instead (SAF-036). A scope that is stopped keeps its order.
    ///
    /// # Errors
    /// [`Fault`] of the store or key, or a scope that the contract does not know.
    pub async fn stop(&self, scope: &str, reason: &str, by: By<'_>) -> Result<Option<u64>, Fault> {
        let level = (scope == "cell").then_some(ServiceLevel::ReadOnly);
        self.restrict(scope, reason, by, Restriction::Stop, level)
            .await
    }

    /// Orders the service level of the cell (recovery §5). Going down needs one person or a
    /// rule; an order for a level never widens another one, since the parts obey the narrowest.
    ///
    /// # Errors
    /// [`Fault`] of the store or key.
    pub async fn level(
        &self,
        level: ServiceLevel,
        reason: &str,
        by: By<'_>,
    ) -> Result<Option<u64>, Fault> {
        self.restrict("cell", reason, by, Restriction::Tighten, Some(level))
            .await
    }

    async fn restrict(
        &self,
        scope: &str,
        reason: &str,
        by: By<'_>,
        restriction: Restriction,
        level: Option<ServiceLevel>,
    ) -> Result<Option<u64>, Fault> {
        let parsed = Scope::read(scope).map_err(|_| Fault::Form)?;
        let now = self.now().await?;
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        alone(&tx).await?;
        let software = matches!(by, By::Software);
        let person = matches!(parsed, Scope::Party(_) | Scope::Account(_));
        if software {
            if let Some(n) = self.standing(&tx, scope, level).await? {
                return Ok(Some(n));
            }
            if matches!(parsed, Scope::Party(_)) && self.too_many(&tx).await? {
                drop(tx);
                drop(client);
                // Stored only: the reaction that runs now would otherwise start itself again.
                let client = self.db.lock().await;
                client
                    .execute(FIND, &[&"stop_limit", &"software"])
                    .await
                    .map_err(db)?;
                return Ok(None);
            }
        }
        let until = (software && person).then(|| now.checked_add(self.settings.stop_max_life));
        let order = Order {
            action: "stop",
            scope,
            reason,
            by: by.word(),
            restriction: Some(restriction),
            level,
            until: until.flatten(),
            lift: None,
        };
        let n = self.number_and_insert(&tx, order, now).await?;
        tx.commit().await.map_err(db)?;
        Ok(Some(n))
    }

    /// An order for this scope and level that still acts.
    async fn standing(
        &self,
        tx: &Transaction<'_>,
        scope: &str,
        level: Option<ServiceLevel>,
    ) -> Result<Option<u64>, Fault> {
        let life = i64::try_from(self.settings.stop_max_life).map_err(|_| Fault::Form)?;
        let standing = "SELECT n FROM watch.stop_order s WHERE action = 'stop' AND scope = $1 \
                        AND level IS NOT DISTINCT FROM $3 AND NOT EXISTS \
                        (SELECT 1 FROM watch.stop_order l WHERE l.action = 'lift' AND l.scope = s.scope \
                             AND (l.of_n = s.n OR (s.scope = 'cell' AND l.of_n > s.n))) \
                        AND (by <> 'software' OR scope !~ '^(party|account):' \
                             OR ordered_at > clock_timestamp() - $2::bigint * interval '1 ms') LIMIT 1";
        let level = level.map(|l| l.write());
        let row = tx.query_opt(standing, &[&scope, &life, &level]).await;
        row.map_err(db)?
            .map(|row| u64::try_from(row.get::<_, i64>(0)).map_err(|_| Fault::Form))
            .transpose()
    }

    async fn too_many(&self, tx: &Transaction<'_>) -> Result<bool, Fault> {
        let count = "SELECT count(*) FROM watch.stop_order WHERE by = 'software' AND action = 'stop' \
                     AND scope LIKE 'party:%' AND ordered_at > clock_timestamp() - interval '1 hour'";
        let done: i64 = tx.query_one(count, &[]).await.map_err(db)?.get(0);
        Ok(done >= self.settings.auto_stop_limit)
    }

    /// Lifts an order with the signatures of two different staff (SAF-033). The database
    /// refuses a lift before `watch.liftWait` has passed. For the cell see [`Watch::widen`].
    ///
    /// # Errors
    /// [`Fault::Signature`] without two good signatures.
    pub async fn lift(
        &self,
        of: u64,
        keys: &impl StaffKeys,
        two: [StaffSigned<'_>; 2],
    ) -> Result<u64, Fault> {
        self.lifted(of, None, keys, two).await
    }

    /// Chooses a wider service level in place of the orders for the cell up to `of`, with two
    /// signatures over that level.
    ///
    /// # Errors
    /// As [`Watch::lift`].
    pub async fn widen(
        &self,
        of: u64,
        level: ServiceLevel,
        keys: &impl StaffKeys,
        two: [StaffSigned<'_>; 2],
    ) -> Result<u64, Fault> {
        self.lifted(of, Some(level), keys, two).await
    }

    async fn lifted(
        &self,
        of: u64,
        level: Option<ServiceLevel>,
        keys: &impl StaffKeys,
        two: [StaffSigned<'_>; 2],
    ) -> Result<u64, Fault> {
        let now = self.now().await?;
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        alone(&tx).await?;
        let of_n = i64::try_from(of).map_err(|_| Fault::Form)?;
        let sql = "SELECT scope FROM watch.stop_order WHERE n = $1 AND action = 'stop'";
        let row = tx.query_opt(sql, &[&of_n]).await.map_err(db)?;
        let scope: String = row.ok_or(Fault::Missing)?.get(0);
        let parsed = Scope::read(&scope).map_err(|_| Fault::Form)?;
        if (parsed == Scope::Cell) != level.is_some() {
            return Err(Fault::Form);
        }
        let content = lift_content(of, &parsed, level, &self.outside.stamp.cell);
        let [first, second] = &two;
        let good = |s: &StaffSigned<'_>| keys.signed(s.staff, content.as_bytes(), s.signature);
        if first.staff == second.staff || !good(first) || !good(second) {
            return Err(Fault::Signature);
        }
        let order = Order {
            action: "lift",
            scope: &scope,
            reason: "lifted",
            by: By::Staff(first.staff).word(),
            restriction: None,
            level,
            until: None,
            lift: Some((of_n, [first, second])),
        };
        let n = self.number_and_insert(&tx, order, now).await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    fn served(&self, stamp: &Stamp, row: &Row, now: u64) -> Result<Served, Fault> {
        let number = |n: i64| u64::try_from(n).map_err(|_| Fault::Form);
        let restriction: Option<String> = row.get(4);
        let level: Option<String> = row.get(5);
        let parts = Parts {
            n: number(row.get(0))?,
            scope: row.get(2),
            reason: row.get(3),
            restriction: restriction
                .map(|r| Restriction::read(&r))
                .transpose()
                .map_err(|_| Fault::Form)?,
            level: level
                .map(|l| ServiceLevel::read(&l))
                .transpose()
                .map_err(|_| Fault::Form)?,
            until: row.get::<_, Option<i64>>(6).map(number).transpose()?,
        };
        let lift = match row.get::<_, Option<i64>>(7) {
            Some(of) => Some(LiftSigned {
                of: number(of)?,
                signers: [(row.get(8), row.get(9)), (row.get(10), row.get(11))],
            }),
            None => None,
        };
        Ok(Served {
            statement: self.signed_for(stamp, &parts.body()?, now)?,
            lift,
        })
    }

    /// The orders after number `after`, signed now, in their order; a lift with what a part
    /// needs to check it itself.
    ///
    /// # Errors
    /// [`Fault`] of the store or key.
    pub async fn orders(&self, after: u64) -> Result<Vec<Served>, Fault> {
        self.signed_orders(after, &self.outside.stamp).await
    }

    /// The number of the last order and the orders after `after`, signed for one part.
    ///
    /// # Errors
    /// [`Fault`] of the store or key, or a name that is no audience.
    pub async fn orders_for(&self, after: u64, part: &str) -> Result<(u64, Vec<Served>), Fault> {
        let mut stamp = self.outside.stamp.clone();
        stamp.audience = Text::read(part).map_err(|_| Fault::Form)?;
        // The last number first: an order that comes between the two is a gap for one second.
        let sql = "SELECT coalesce(max(n), 0) FROM watch.stop_order";
        let row = self.db.lock().await.query_one(sql, &[]).await;
        let last = u64::try_from(row.map_err(db)?.get::<_, i64>(0)).map_err(|_| Fault::Form)?;
        Ok((last, self.signed_orders(after, &stamp).await?))
    }

    async fn signed_orders(&self, after: u64, stamp: &Stamp) -> Result<Vec<Served>, Fault> {
        let now = self.now().await?;
        let after = i64::try_from(after).map_err(|_| Fault::Form)?;
        let rows = self.db.lock().await.query(SERVE, &[&after]).await;
        let rows = rows.map_err(db)?;
        rows.iter()
            .map(|row| self.served(stamp, row, now))
            .collect()
    }

    /// A part confirms that it acts on an order.
    ///
    /// # Errors
    /// [`Fault::Store`] also for an order that does not exist.
    pub async fn confirm(&self, n: u64, part: &str) -> Result<(), Fault> {
        let n = i64::try_from(n).map_err(|_| Fault::Form)?;
        let sql = "INSERT INTO watch.confirmation VALUES ($1, $2) ON CONFLICT DO NOTHING";
        self.db
            .lock()
            .await
            .execute(sql, &[&n, &part])
            .await
            .map(drop)
            .map_err(db)
    }

    /// Cuts off every known part that has not confirmed an order within `watch.stopAck`
    /// (SAF-031). Returns the parts.
    ///
    /// # Errors
    /// The fault of the network: the part is tried again at the next call.
    pub async fn enforce(&self, network: &impl Network) -> Result<Vec<String>, Fault> {
        let sql = "SELECT DISTINCT r.part FROM watch.record r, watch.stop_order s \
                   WHERE s.ordered_at < clock_timestamp() - $1::bigint * interval '1 ms' \
                     AND (s.scope NOT LIKE 'part:%' OR s.scope = 'part:' || r.part) \
                     AND NOT EXISTS (SELECT 1 FROM watch.confirmation c WHERE c.n = s.n AND c.part = r.part) \
                   ORDER BY r.part";
        let rows = self
            .db
            .lock()
            .await
            .query(sql, &[&self.settings.stop_ack])
            .await
            .map_err(db)?;
        let parts: Vec<String> = rows.iter().map(|r| r.get(0)).collect();
        for part in &parts {
            network.cut_off(part)?;
        }
        Ok(parts)
    }

    /// Stores a finding and reacts to it.
    pub(crate) async fn finding(&self, kind: &str, subject: &str) -> Result<(), Fault> {
        {
            let client = self.db.lock().await;
            client.execute(FIND, &[&kind, &subject]).await.map_err(db)?;
        }
        Box::pin(self.handle()).await
    }

    /// Stores what was found in the transaction that found it: a stop between commit and
    /// order loses no finding, since the reaction runs for every finding not yet handled. One
    /// that is found again is handled again, so that a lift does not blind the watch.
    pub(crate) async fn note(tx: &Transaction<'_>, found: &Found) -> Result<(), Fault> {
        for (kind, scope) in found {
            tx.execute(FIND, &[kind, scope]).await.map_err(db)?;
        }
        Ok(())
    }

    /// Stores the findings and reacts without a person (SAF-032).
    pub(crate) async fn react(&self, found: Found) -> Result<(), Fault> {
        {
            let mut client = self.db.lock().await;
            let tx = client.transaction().await.map_err(db)?;
            Self::note(&tx, &found).await?;
            tx.commit().await.map_err(db)?;
        }
        self.handle().await
    }
}

/// What the body of an order is made of.
struct Parts<'a> {
    n: u64,
    scope: &'a str,
    reason: &'a str,
    restriction: Option<Restriction>,
    level: Option<ServiceLevel>,
    until: Option<u64>,
}

impl Parts<'_> {
    fn body(&self) -> Result<Stop, Fault> {
        let scope = Scope::read(self.scope).map_err(|_| Fault::Form)?;
        let action = match self.restriction {
            Some(restriction) => StopAction::Restrict(Restrict {
                restriction,
                scope,
                level: self.level,
            }),
            None => StopAction::Lift(UnprovenLift {
                scope,
                level: self.level,
                needs: LiftProof::TwoStaff,
            }),
        };
        Ok(Stop {
            n: self.n,
            action,
            reason: Text::read(self.reason).map_err(|_| Fault::Form)?,
            until: self.until.map(at).transpose()?,
        })
    }
}
