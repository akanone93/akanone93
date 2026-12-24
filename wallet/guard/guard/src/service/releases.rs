// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `guard.ApplyReleases`: the guard's own list of the approved releases of the plugins.

use deadpool_postgres::Transaction;
use proofs::{Effect, Instant, Language, StaffKind, Text, Word as _};
use tokio_postgres::types::ToSql;

use super::{Clock, Guard, Operation, Signer, within};
use crate::canonical::Sheet;
use crate::refusal::GuardError;
use crate::request::StaffSignature;
use crate::staff::{StaffList, When};
use crate::store::journal::{self, Pack, Unpack};
use crate::store::{self, Fault, maybe};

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

impl ReleaseChange {
    fn pack(&self, now: Instant) -> Pack {
        let languages: Vec<String> = self.languages.iter().map(proofs::Word::write).collect();
        Pack::default()
            .at(now)
            .number(u64::from(self.ended))
            .text(self.digest.as_str())
            .text(&languages.join(" "))
            .signatures(&self.signatures)
    }

    /// The change behind its moment.
    pub(super) fn unpack(proof: &mut Unpack<'_>) -> Result<Self, Fault> {
        let ended = proof.number()? != 0;
        let digest = proof.word()?;
        let languages = proof.text()?;
        let languages = languages.split_whitespace().map(Language::read);
        Ok(Self {
            digest,
            languages: languages.collect::<Result<_, _>>().map_err(|_| Fault)?,
            ended,
            signatures: proof.signatures()?,
        })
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
        within(async move {
            self.may(Operation::ApplyReleases, caller)?;
            let mut client = self.pool.get().await.map_err(Fault::from)?;
            let (transaction, now) = if changes.iter().all(|change| change.ended) {
                self.taking(&mut client).await?
            } else {
                self.adding(caller, &mut client).await?
            };
            // An end is checked against the staff that the chain proves, as an approval is.
            self.advance(&*transaction, &mut *self.proven.lock().await)
                .await?;
            let list = store::staff::load(&*transaction).await?;
            for change in changes {
                let staff = self.signed(&list, change, now)?;
                if enter(&transaction, change, &staff).await? {
                    let digest = change.digest.as_str();
                    journal::note(&*transaction, "release", digest, &change.pack(now)).await?;
                }
            }
            let adds = changes.iter().any(|change| !change.ended);
            self.seal(&*transaction, adds).await?;
            transaction.commit().await.map_err(Fault::from)?;
            Ok(())
        })
        .await
    }

    pub(super) fn signed(
        &self,
        list: &StaffList,
        change: &ReleaseChange,
        now: Instant,
    ) -> Result<[String; 2], GuardError> {
        let when = When {
            now,
            day_begins: self.home.day_begins(),
            origins: &self.home.origins,
        };
        let complete = change.complete().map_err(|_| REFUSED)?;
        let (content, effect, staff) = if change.ended {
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
            let staff = [signed.staff.clone(), signed.staff];
            (signed.content, Effect::Tightens, staff)
        } else {
            let two = list.check_two(&change.signatures, (&PREPARES, APPROVES), when);
            let two = two.ok_or(REFUSED)?;
            (two.content, Effect::Loosens, two.staff)
        };
        let fits = content.kind == StaffKind::Config
            && content.op.as_str() == "guard.ApplyReleases"
            && content.reference == change.digest
            && content.effect == effect
            && content.compare(complete.as_bytes()).is_ok();
        if fits { Ok(staff) } else { Err(REFUSED) }
    }
}

async fn enter(
    transaction: &Transaction<'_>,
    change: &ReleaseChange,
    [first, second]: &[String; 2],
) -> Result<bool, GuardError> {
    let languages: Vec<String> = change.languages.iter().map(proofs::Word::write).collect();
    let digest = change.digest.as_str();
    if !change.ended && languages.is_empty() {
        return Err(REFUSED);
    }
    let query = "SELECT guard.put_release($1, $2, $3, $4, $5)";
    let values: [&(dyn ToSql + Sync); 5] = [&digest, &languages, &change.ended, first, second];
    let row = maybe(&**transaction, query, &values).await?.ok_or(Fault)?;
    // An ending that is there already, or an approval that was entered before, is the same.
    let written: bool = row.try_get(0).map_err(Fault::from)?;
    if change.ended || written {
        return Ok(written);
    }
    let same = "SELECT 1 FROM guard.release WHERE digest = $1 AND languages = $2 AND NOT ended";
    let found = maybe(&**transaction, same, &[&digest, &languages]).await?;
    found.map(|_| false).ok_or(REFUSED)
}
