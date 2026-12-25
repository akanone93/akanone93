// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The automatic reactions of watch §15, without a person. Orders go to the parts; what the
//! machines and staff must do is written down and handed to [`Hands`] until it is done.

use proofs::{Exit, Scope, ServiceLevel, Word as _};
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault};

use crate::verdict::Unseal;
use crate::{By, Watch, db};

/// What the watch does outside its own database, without the help of the part concerned.
pub trait Hands {
    /// Carries out `kind` for `subject`: `replace` and `replace_keep_memory` an instance,
    /// `cut_off` a part with its certificate, `withdraw_role` of a module's database,
    /// `halve_rate` of a part, `call_staff` about a finding.
    ///
    /// # Errors
    /// [`Fault::Store`] if it was not done; it is asked again.
    fn carry_out(&self, kind: &str, subject: &str) -> Result<(), Fault>;
}

const EXITS: [Exit; 9] = [
    Exit::Bank,
    Exit::Network,
    Exit::Abroad,
    Exit::Biller,
    Exit::Partner,
    Exit::Card,
    Exit::Cash,
    Exit::Settlement,
    Exit::Wallet,
];

/// How many findings of a group within ten minutes are counted.
const RECENT: &str = "SELECT count(*) FROM watch.finding WHERE kind = ANY($1) AND subject LIKE $2 \
                      AND found_at > clock_timestamp() - interval '10 minutes'";

/// Findings about rows that were changed as no part may change them.
const UNCAUSED: [&str; 9] = [
    "change_altered",
    "change_differs",
    "uncaused_change",
    "row_removed",
    "line_again",
    "line_changed",
    "owner_changed",
    "movement_changed",
    "journal_changed",
];

const BEHAVIOUR: [&str; 3] = ["sides_differ", "foreign_call", "forbidden_ability"];
const CHAIN: [&str; 2] = ["chain_broken", "silent_part"];

/// The part of an instance that a finding names: `instance:<part>/<instance>` or the stream
/// `records.<part>.<instance>`.
fn part_of(subject: &str) -> Option<(&str, String)> {
    let (part, instance) = match subject.strip_prefix("instance:") {
        Some(rest) => rest.split_once('/')?,
        None => subject.strip_prefix("records.")?.split_once('.')?,
    };
    // The chain names the instance and the module; the instance is what is replaced.
    let instance = instance.split_once('.').map_or(instance, |(one, _)| one);
    Some((part, format!("{part}/{instance}")))
}

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    async fn action(&self, kind: &str, subject: &str) -> Result<(), Fault> {
        let sql = "INSERT INTO watch.action (kind, subject) VALUES ($1, $2) ON CONFLICT DO NOTHING";
        let client = self.db.lock().await;
        client.execute(sql, &[&kind, &subject]).await.map_err(db)?;
        Ok(())
    }

    async fn recent(&self, kinds: &[&str], like: &str) -> Result<i64, Fault> {
        let client = self.db.lock().await;
        let row = client.query_one(RECENT, &[&kinds, &like]).await;
        Ok(row.map_err(db)?.get(0))
    }

    async fn order(&self, scope: &str, reason: &str) -> Result<(), Fault> {
        // A finding about a single movement names nothing that an order can stop.
        if Scope::read(scope).is_ok() {
            self.stop(scope, reason, By::Software).await?;
        }
        Ok(())
    }

    /// The connector and the exit that it serves; every exit where none was entered.
    async fn connector_and_exit(&self, subject: &str, reason: &str) -> Result<(), Fault> {
        self.order(subject, reason).await?;
        let Some(connector) = subject.strip_prefix("connector:") else {
            return Ok(());
        };
        let sql = "SELECT exit FROM watch.connector_exit WHERE connector = $1";
        let row = self.db.lock().await.query_opt(sql, &[&connector]).await;
        if let Some(row) = row.map_err(db)? {
            return self
                .order(&format!("exit:{}", row.get::<_, &str>(0)), reason)
                .await;
        }
        for exit in EXITS {
            self.order(&format!("exit:{}", exit.write()), reason)
                .await?;
        }
        Ok(())
    }

    /// With 3 false movements in 10 min the cell goes to `tightened`, with 10 to `safe`.
    async fn false_movements(&self) -> Result<(), Fault> {
        let count = self.recent(&["false_movement"], "movement:%").await?;
        let level = match count {
            10.. => ServiceLevel::Safe,
            3.. => ServiceLevel::Tightened,
            _ => return Ok(()),
        };
        self.level(level, "false_movement", By::Software).await?;
        Ok(())
    }

    /// Replaces the instance; the third finding of its part within 10 min stops the part.
    async fn instance(&self, kinds: &[&str], subject: &str, keep: bool) -> Result<(), Fault> {
        let Some((part, instance)) = part_of(subject) else {
            return self.order(subject, "chain_broken").await;
        };
        let how = if keep {
            "replace_keep_memory"
        } else {
            "replace"
        };
        self.action(how, &instance).await?;
        let this = self.recent(kinds, &format!("instance:{part}/%")).await?;
        let stream = self.recent(kinds, &format!("records.{part}.%")).await?;
        if this.saturating_add(stream) >= 3 {
            self.order(&format!("part:{part}"), "repeated").await?;
        }
        Ok(())
    }

    async fn reaction(&self, kind: &str, subject: &str) -> Result<(), Fault> {
        match kind {
            "false_movement" => {
                self.order(subject, kind).await?;
                self.false_movements().await?;
            }
            // The reason travels to every part: it must not say that there was a decoy.
            "decoy_touched" => self.order(subject, "finding").await?,
            "unproven_movement" | "foreign_signature" | "foreign_release" => {
                self.order(subject, kind).await?;
            }
            "permit_without_instruction" | "outside_without_permit" | "message_differs" => {
                self.connector_and_exit(subject, kind).await?;
            }
            "foreign_schema" => {
                self.order(subject, kind).await?;
                self.action("withdraw_role", subject).await?;
            }
            _ if UNCAUSED.contains(&kind) => {
                self.order(subject, kind).await?;
                self.action("replace", subject).await?;
            }
            _ if CHAIN.contains(&kind) => self.instance(&CHAIN, subject, false).await?,
            _ if BEHAVIOUR.contains(&kind) => self.instance(&BEHAVIOUR, subject, true).await?,
            "foreign_program" => {
                self.order(subject, kind).await?;
                self.action("cut_off", subject).await?;
            }
            "unusual_amount" => {
                let part = subject.strip_prefix("part:").unwrap_or(subject);
                let part = part.split('/').next().unwrap_or(part);
                // The first halves the rate; a second one stops.
                if self.recent(&[kind], &format!("part:{part}/%")).await? >= 2 {
                    self.order(&format!("part:{part}"), kind).await?;
                } else {
                    self.action("halve_rate", part).await?;
                }
            }
            "inbound_unconfirmed" => {
                if let Some(connector) = subject.strip_prefix("connector:") {
                    let connector = connector.split('/').next().unwrap_or(connector);
                    let sql =
                        "INSERT INTO watch.connector_blocked VALUES ($1) ON CONFLICT DO NOTHING";
                    let client = self.db.lock().await;
                    client.execute(sql, &[&connector]).await.map_err(db)?;
                }
            }
            "day_difference" => {
                self.level(ServiceLevel::Tightened, kind, By::Software)
                    .await?;
            }
            // `cap_reached`, `stop_limit`, `proof_missing` and anything else: staff are called.
            _ => {}
        }
        // Every finding here is of the severity high or above.
        self.action("call_staff", &format!("{kind} {subject}"))
            .await
    }

    /// Reacts to every finding that has no reaction yet.
    ///
    /// # Errors
    /// [`Fault`] of the store or key; the finding stays open and is tried again.
    pub(crate) async fn handle(&self) -> Result<(), Fault> {
        let sql = "SELECT id, kind, subject FROM watch.finding WHERE NOT handled ORDER BY id";
        let rows = self.db.lock().await.query(sql, &[]).await.map_err(db)?;
        for row in rows {
            let (id, kind, subject): (i64, &str, &str) = (row.get(0), row.get(1), row.get(2));
            // A reaction may itself find that the limit of stops is reached: that finding is
            // handled by the next call.
            Box::pin(self.reaction(kind, subject)).await?;
            let done = "UPDATE watch.finding SET handled = true WHERE id = $1";
            let client = self.db.lock().await;
            client.execute(done, &[&id]).await.map_err(db)?;
        }
        Ok(())
    }

    /// Has everything done that reactions ask of the machines and of staff.
    ///
    /// # Errors
    /// The fault of `hands`: what was not done is asked again at the next call.
    pub async fn act(&self, hands: &impl Hands) -> Result<usize, Fault> {
        self.handle().await?;
        let sql =
            "SELECT id, kind, subject FROM watch.action WHERE NOT done ORDER BY id LIMIT 1000";
        let rows = self.db.lock().await.query(sql, &[]).await.map_err(db)?;
        let mut failed = None;
        let mut done = 0_usize;
        for row in rows {
            // One that fails does not hold the others back.
            if let Err(fault) = hands.carry_out(row.get(1), row.get(2)) {
                failed = Some(fault);
                continue;
            }
            let update = "UPDATE watch.action SET done = true WHERE id = $1";
            let client = self.db.lock().await;
            let id: i64 = row.get(0);
            client.execute(update, &[&id]).await.map_err(db)?;
            done = done.saturating_add(1);
        }
        failed.map_or(Ok(done), Err)
    }
}
