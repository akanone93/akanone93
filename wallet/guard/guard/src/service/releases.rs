// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `guard.ApplyReleases`: the guard's own list of the approved releases of the plugins.

use deadpool_postgres::Transaction;
use proofs::{Effect, Instant, Language, StaffKind, Text};
use tokio_postgres::types::ToSql;

use super::{Clock, Guard, Operation, Signer};
use crate::canonical::Sheet;
use crate::refusal::GuardError;
use crate::request::StaffSignature;
use crate::staff::{StaffList, When};
use crate::store::{self, Fault, maybe, run};

const REFUSED: GuardError = GuardError::EvidenceInvalid;
const PREPARES: [&str; 2] = ["wallet.config.edit", "wallet.config.approve"];
const APPROVES: &str = "wallet.config.approve";
const ENDS: [&str; 3] = [
    "wallet.config.approve",
    "wallet.config.activate",
    "wallet.config.emergency",
];

/// The approval or the end of one release.
#[derive(Clone)]
pub struct ReleaseChange {
    /// Digest of the release.
    pub digest: Text,
    /// Its languages.
    pub languages: Vec<Language>,
    /// It ends; it never counts again.
    pub ended: bool,
    /// Two for an approval, one for an end.
    pub signatures: Vec<StaffSignature>,
}

impl ReleaseChange {
    /// The complete content whose hash the signatures name in `digest`.
    ///
    /// # Errors
    /// The refusal of the canonical form.
    pub fn complete(&self) -> Result<String, proofs::Refusal> {
        let languages = self.languages.iter().map(proofs::Word::write).collect();
        Sheet::default()
            .text("digest", self.digest.as_str())
            .list("languages", languages)
            .text("state", if self.ended { "ended" } else { "approved" })
            .write()
    }
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// Takes approvals and ends of releases, all or none. An approval needs two persons, an end
    /// one and acts at once.
    ///
    /// # Errors
    /// `EVIDENCE_INVALID`; `GUARD_UNAVAILABLE`.
    pub async fn apply_releases(
        &self,
        caller: &str,
        changes: &[ReleaseChange],
    ) -> Result<(), GuardError> {
        self.may(Operation::ApplyReleases, caller)?;
        let mut client = self.pool.get().await.map_err(Fault::from)?;
        let (transaction, now) = if changes.iter().all(|change| change.ended) {
            self.taking(&mut client).await?
        } else {
            self.adding(&mut client).await?
        };
        let list = store::staff::load(&*transaction).await?;
        for change in changes {
            self.signed(&list, change, now)?;
            enter(&transaction, change).await?;
        }
        transaction.commit().await.map_err(Fault::from)?;
        Ok(())
    }

    fn signed(
        &self,
        list: &StaffList,
        change: &ReleaseChange,
        now: Instant,
    ) -> Result<(), GuardError> {
        let when = When {
            now,
            day_begins: self.home.day_begins(),
            origins: &self.home.origins,
        };
        let complete = change.complete().map_err(|_| REFUSED)?;
        let (content, effect) = if change.ended {
            let [signature] = change.signatures.as_slice() else {
                return Err(REFUSED);
            };
            let signed = list.check(signature, when).ok_or(REFUSED)?;
            if !ENDS
                .iter()
                .any(|right| list.has(&signed.staff, right, when))
            {
                return Err(REFUSED);
            }
            (signed.content, Effect::Tightens)
        } else {
            let two = list.check_two(&change.signatures, (&PREPARES, APPROVES), when);
            (two.ok_or(REFUSED)?.content, Effect::Loosens)
        };
        let fits = content.kind == StaffKind::Config
            && content.op.as_str() == "guard.ApplyReleases"
            && content.reference == change.digest
            && content.effect == effect
            && content.compare(complete.as_bytes()).is_ok();
        if fits { Ok(()) } else { Err(REFUSED) }
    }
}

async fn enter(transaction: &Transaction<'_>, change: &ReleaseChange) -> Result<(), GuardError> {
    let languages: Vec<String> = change.languages.iter().map(proofs::Word::write).collect();
    let digest = change.digest.as_str();
    if change.ended {
        // Also a release that has not arrived yet.
        let query = "INSERT INTO guard.release AS r (digest, languages, ended) \
                     VALUES ($1, $2, true) ON CONFLICT (digest) DO UPDATE SET ended = true \
                     WHERE NOT r.ended";
        run(&**transaction, query, &[&digest, &languages]).await?;
        return Ok(());
    }
    if languages.is_empty() {
        return Err(REFUSED);
    }
    let query = "INSERT INTO guard.release (digest, languages) VALUES ($1, $2) \
                 ON CONFLICT (digest) DO NOTHING";
    let values: [&(dyn ToSql + Sync); 2] = [&digest, &languages];
    if run(&**transaction, query, &values).await? == 1 {
        return Ok(());
    }
    let same = "SELECT 1 FROM guard.release WHERE digest = $1 AND languages = $2 AND NOT ended";
    let found = maybe(&**transaction, same, &values).await?;
    found.map(|_| ()).ok_or(REFUSED)
}
