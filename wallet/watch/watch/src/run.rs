// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The run of the watch: calls the pieces on time, and compares the snapshot numbers of the
//! parts with the approved releases (SAF-030, SAF-062, CFG-049).
//!
//! Nothing of the run is held in memory: after a restart the first tick reacts to every finding
//! without a reaction, cuts off every part that has not confirmed and asks again for what was
//! not done. A watch that does not run sends no cover, and the last one expires.

use std::time::Duration;

use wallet_verify::roots::{Signer, Stamp};
use wallet_verify::{Archive, Fault};

use crate::books::Found;
use crate::verdict::Unseal;
use crate::{Hands, Network, Watch, db};

/// How long after its time a release must be in use, in ms.
const RELEASE_GRACE: u64 = 600_000;

/// An approved release of the configuration.
#[derive(Clone, Copy)]
pub struct Approved {
    /// Its snapshot number.
    pub number: i64,
    /// From when on it is in force, in ms.
    pub from_ms: u64,
}

/// What the run reaches outside the database.
pub trait Surroundings: Hands + Network {
    /// Sends the signed batches of a cover to the parts.
    ///
    /// # Errors
    /// [`Fault::Store`]; the next tick sends a new cover.
    fn cover(&self, batches: &[String]) -> Result<(), Fault>;

    /// The releases whose approvals the implementation has checked.
    ///
    /// # Errors
    /// [`Fault::Store`].
    fn releases(&self) -> Result<Vec<Approved>, Fault>;
}

/// The snapshot number that each part told last; none for one that never told and has been
/// known for longer than the grace.
const TOLD: &str = "SELECT p.part, (SELECT r.number FROM watch.record r WHERE r.part = p.part \
    AND r.kind = 'config' AND r.number IS NOT NULL ORDER BY r.at_ms DESC, r.seq DESC LIMIT 1), \
    p.since < clock_timestamp() - interval '10 minutes' \
    FROM (SELECT part, min(received_at) AS since FROM watch.record GROUP BY part) p";

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    /// Compares what each part uses with the approved releases (CFG-049): a number of no
    /// approved release is a finding, and so is a part that does not use a release 10 min after
    /// its time.
    ///
    /// # Errors
    /// [`Fault`] of the store or key.
    pub async fn compare_snapshots(&self, approved: &[Approved]) -> Result<(), Fault> {
        let now = self.now().await?;
        let due = approved
            .iter()
            .filter(|a| a.from_ms.saturating_add(RELEASE_GRACE) <= now)
            .map(|a| a.number)
            .max();
        let rows = self.db.lock().await.query(TOLD, &[]).await.map_err(db)?;
        let mut found = Found::new();
        for row in rows {
            let part = format!("part:{}", row.get::<_, &str>(0));
            match row.get::<_, Option<i64>>(1) {
                Some(n) if !approved.iter().any(|a| a.number == n) => {
                    found.insert(("snapshot_unknown", part));
                }
                Some(n) if due.is_some_and(|due| n < due) => {
                    found.insert(("snapshot_old", part));
                }
                None if due.is_some() && row.get(2) => {
                    found.insert(("snapshot_old", part));
                }
                _ => {}
            }
        }
        self.react(found).await
    }

    /// One round: first what a stop still needs, then verdicts, comparisons and the cover. A
    /// step that fails does not hold up the others. Returns the faults.
    pub async fn tick(&self, around: &impl Surroundings) -> Vec<Fault> {
        let mut faults = Vec::new();
        faults.extend(self.handle().await.err());
        faults.extend(self.enforce(around).await.err());
        faults.extend(self.act(around).await.err());
        faults.extend(self.overdue_proofs().await.err());
        faults.extend(self.compare().await.err());
        match around.releases() {
            Ok(approved) => faults.extend(self.compare_snapshots(&approved).await.err()),
            Err(fault) => faults.push(fault),
        }
        match self.cover().await {
            Ok(batches) => faults.extend(around.cover(&batches).err()),
            Err(fault) => faults.push(fault),
        }
        faults
    }

    /// Ticks every `watch.coverInterval` and makes a root every `watch.rootInterval`, until
    /// `ended` says so. `report` hears every fault.
    pub async fn run<T: Signer>(
        &self,
        around: &impl Surroundings,
        second: (&Stamp, &T),
        ended: impl Fn() -> bool,
        report: impl Fn(Fault),
    ) {
        let mut ticks = tokio::time::interval(Duration::from_millis(250));
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // Counted in ticks: a root every 240 of them.
        let mut until_root = 0_u16;
        while !ended() {
            ticks.tick().await;
            self.tick(around).await.into_iter().for_each(&report);
            until_root = until_root.saturating_sub(1);
            if until_root == 0 {
                match self.root(second).await {
                    Ok(_) => until_root = 240,
                    Err(fault) => report(fault),
                }
            }
        }
    }
}
