// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stop orders: numbered without gaps, signed, confirmed by the parts, and lifted by nobody
//! alone (SAF-030 to SAF-036).

use proofs::{
    Instant, LiftProof, Restrict, Restriction, Scope, ServiceLevel, Stop, StopAction, Text,
    UnprovenLift, Word as _,
};
use tokio_postgres::Transaction;
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault};

use crate::books::Found;
use crate::verdict::Unseal;
use crate::{Watch, db};

/// How long the signature of an order can be used.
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

/// The watch's own copy of the keys of the staff who may lift.
pub trait StaffKeys {
    /// Whether this person has the right and has signed these bytes.
    fn signed(&self, staff: &str, content: &[u8], signature: &[u8]) -> bool;
}

/// One signature of a lift.
pub struct StaffSigned<'a> {
    /// The staff person.
    pub staff: &'a str,
    /// The signature over `lift <order> <scope> <cell>`.
    pub signature: &'a [u8],
}

struct Order<'a> {
    action: StopAction,
    word: &'a str,
    scope: &'a str,
    reason: &'a str,
    by: String,
    of: Option<i64>,
    signers: (Option<&'a str>, Option<&'a str>),
    until: Option<u64>,
}

const INSERT: &str = "INSERT INTO watch.stop_order (n, action, scope, reason, by, of_n, first_signer, \
                      second_signer, statement) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)";

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    async fn number_and_insert(
        &self,
        tx: &Transaction<'_>,
        order: Order<'_>,
        now: u64,
    ) -> Result<u64, Fault> {
        let next = "SELECT coalesce(max(n), 0) + 1 FROM watch.stop_order";
        let n: i64 = tx.query_one(next, &[]).await.map_err(db)?.get(0);
        let number = u64::try_from(n).map_err(|_| Fault::Form)?;
        let at = |ms| Instant::from_millis(ms).map_err(|_| Fault::Form);
        let body = Stop {
            n: number,
            action: order.action,
            reason: Text::read(order.reason).map_err(|_| Fault::Form)?,
            until: order.until.map(at).transpose()?,
        };
        let id = crate::ids::id("stp_", u128::from(number))?;
        let expires = now.checked_add(LIFE).ok_or(Fault::Form)?;
        let signed =
            self.outside
                .stamp
                .sign(&self.outside.signer, &id, (at(now)?, at(expires)?), &body)?;
        let values: [&(dyn tokio_postgres::types::ToSql + Sync); 9] = [
            &n,
            &order.word,
            &order.scope,
            &order.reason,
            &order.by,
            &order.of,
            &order.signers.0,
            &order.signers.1,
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
        let parsed = Scope::read(scope).map_err(|_| Fault::Form)?;
        let now = self.now().await?;
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        // One writer of orders at a time: the numbers have no gaps.
        tx.batch_execute("SELECT pg_advisory_xact_lock(1)")
            .await
            .map_err(db)?;
        let software = matches!(by, By::Software);
        let person = matches!(parsed, Scope::Party(_) | Scope::Account(_));
        if software {
            let life = i64::try_from(self.settings.stop_max_life).map_err(|_| Fault::Form)?;
            let standing = "SELECT n FROM watch.stop_order s WHERE action = 'stop' AND scope = $1 AND NOT EXISTS \
                            (SELECT 1 FROM watch.stop_order l WHERE l.action = 'lift' AND l.of_n = s.n) \
                            AND (by <> 'software' OR scope !~ '^(party|account):' \
                                 OR ordered_at > clock_timestamp() - $2::bigint * interval '1 ms') LIMIT 1";
            if let Some(row) = tx.query_opt(standing, &[&scope, &life]).await.map_err(db)? {
                return u64::try_from(row.get::<_, i64>(0))
                    .map(Some)
                    .map_err(|_| Fault::Form);
            }
        }
        if software && matches!(parsed, Scope::Party(_)) {
            let count = "SELECT count(*) FROM watch.stop_order WHERE by = 'software' AND action = 'stop' \
                         AND scope LIKE 'party:%' \
                         AND ordered_at > clock_timestamp() - interval '1 hour'";
            let done: i64 = tx.query_one(count, &[]).await.map_err(db)?.get(0);
            if done >= self.settings.auto_stop_limit {
                drop(tx);
                drop(client);
                self.finding("stop_limit", "software").await?;
                return Ok(None);
            }
        }
        let until = (software && person).then(|| now.checked_add(self.settings.stop_max_life));
        let order = Order {
            action: StopAction::Restrict(Restrict {
                restriction: Restriction::Stop,
                level: (parsed == Scope::Cell).then_some(ServiceLevel::ReadOnly),
                scope: parsed,
            }),
            word: "stop",
            scope,
            reason,
            by: by.word(),
            of: None,
            signers: (None, None),
            until: until.flatten(),
        };
        let n = self.number_and_insert(&tx, order, now).await?;
        tx.commit().await.map_err(db)?;
        Ok(Some(n))
    }

    /// Lifts an order with the signatures of two different staff (SAF-033). The database
    /// refuses a lift before `watch.liftWait` has passed. The cell is not lifted here: a wider
    /// level is a level order, which this build does not make.
    ///
    /// # Errors
    /// [`Fault::Signature`] without two good signatures.
    pub async fn lift(
        &self,
        of: u64,
        keys: &impl StaffKeys,
        two: [StaffSigned<'_>; 2],
    ) -> Result<u64, Fault> {
        let now = self.now().await?;
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        tx.batch_execute("SELECT pg_advisory_xact_lock(1)")
            .await
            .map_err(db)?;
        let of_n = i64::try_from(of).map_err(|_| Fault::Form)?;
        let sql = "SELECT scope FROM watch.stop_order WHERE n = $1 AND action = 'stop'";
        let row = tx
            .query_opt(sql, &[&of_n])
            .await
            .map_err(db)?
            .ok_or(Fault::Missing)?;
        let scope: String = row.get(0);
        let content = format!(
            "lift {} {scope} {}",
            of.write(),
            self.outside.stamp.cell.write()
        );
        let [first, second] = two;
        let good = |s: &StaffSigned<'_>| keys.signed(s.staff, content.as_bytes(), s.signature);
        if first.staff == second.staff || !good(&first) || !good(&second) {
            return Err(Fault::Signature);
        }
        let parsed = Scope::read(&scope).map_err(|_| Fault::Form)?;
        if parsed == Scope::Cell {
            return Err(Fault::Form);
        }
        let order = Order {
            action: StopAction::Lift(UnprovenLift {
                scope: parsed,
                level: None,
                needs: LiftProof::TwoStaff,
            }),
            word: "lift",
            scope: &scope,
            reason: "lifted",
            by: By::Staff(first.staff).word(),
            of: Some(of_n),
            signers: (Some(first.staff), Some(second.staff)),
            until: None,
        };
        let n = self.number_and_insert(&tx, order, now).await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// The orders after number `after`, signed, in their order.
    ///
    /// # Errors
    /// [`Fault::Store`].
    pub async fn orders(&self, after: u64) -> Result<Vec<String>, Fault> {
        let after = i64::try_from(after).map_err(|_| Fault::Form)?;
        let sql = "SELECT statement FROM watch.stop_order WHERE n > $1 ORDER BY n LIMIT 1000";
        let rows = self
            .db
            .lock()
            .await
            .query(sql, &[&after])
            .await
            .map_err(db)?;
        Ok(rows.iter().map(|r| r.get(0)).collect())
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

    /// Stores a finding once.
    pub(crate) async fn finding(&self, kind: &str, subject: &str) -> Result<(), Fault> {
        let sql =
            "INSERT INTO watch.finding (kind, subject) VALUES ($1, $2) ON CONFLICT DO NOTHING";
        self.db
            .lock()
            .await
            .execute(sql, &[&kind, &subject])
            .await
            .map(drop)
            .map_err(db)
    }

    /// Stores what was found in the transaction that found it: a stop between commit and
    /// order loses no finding.
    pub(crate) async fn note(tx: &Transaction<'_>, found: &Found) -> Result<(), Fault> {
        let sql =
            "INSERT INTO watch.finding (kind, subject) VALUES ($1, $2) ON CONFLICT DO NOTHING";
        for (kind, scope) in found {
            tx.execute(sql, &[kind, scope]).await.map_err(db)?;
        }
        Ok(())
    }

    /// The reaction without a person: a finding and a stop for each (SAF-032).
    pub(crate) async fn react(&self, found: Found) -> Result<(), Fault> {
        for (kind, scope) in found {
            self.finding(kind, &scope).await?;
            self.stop(&scope, kind, By::Software).await?;
        }
        Ok(())
    }
}
