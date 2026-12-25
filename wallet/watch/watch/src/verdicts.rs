// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `watch.GetVerdicts` (SAF-045): two words and nothing else, so that nothing about reasons,
//! checks, findings or decoys leaves the watch on this way.

use std::collections::BTreeSet;

use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault};

use crate::verdict::Unseal;
use crate::{Watch, db};

/// What can be shown about a movement. No part decides anything with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// `proven`.
    Proven,
    /// `not yet proven`: whatever else is the case, also for an ID that is not known.
    NotYetProven,
}

/// The most movements of one question.
const MOST: usize = 100;

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    /// The verdicts of up to 100 movements, by their stored IDs, in the order asked.
    ///
    /// # Errors
    /// [`Fault::Form`] for more, [`Fault::Store`] also for an ID that is none.
    pub async fn verdicts(&self, movements: &[&str]) -> Result<Vec<Verdict>, Fault> {
        if movements.len() > MOST {
            return Err(Fault::Form);
        }
        let sql = "SELECT id::text FROM watch.movement WHERE id = ANY ($1::text[]::uuid[]) \
                   AND verdict = 'proven'";
        let rows = self.db.lock().await.query(sql, &[&movements]).await;
        let proven: BTreeSet<String> = rows.map_err(db)?.iter().map(|r| r.get(0)).collect();
        let one = |id: &&str| {
            if proven.contains(*id) {
                Verdict::Proven
            } else {
                Verdict::NotYetProven
            }
        };
        Ok(movements.iter().map(one).collect())
    }
}
