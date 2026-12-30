// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Submission for signatures and what comes back from `staff` (CFG-040, 043, 046).

use std::collections::BTreeSet;
use std::time::Duration;

use kit_contract::{Admitted, Halt, Refusal, Refused};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, StaffChangeId};

use crate::activate::{advance, free, halt, hold};
use crate::checks::Documents;
use crate::life::Fault;
use crate::module::{Configuration, damaged, database, etag_number, id, in_force, row};
use crate::queries::{
    Approve, OpenChanges, Sealed, SealedMembers, Signatures, Submission, Unsilent,
};
use crate::sealed::{Release, releases};
use crate::sign::{
    Content, Outcome, Proposal, Signature, Subject, effect_of, signed, waited, word,
};
use crate::{ConfigEffect, ConfigError, ConfigState, op};

/// What the module of the rules would say, which this module says in its place.
mod unready {
    kit_contract::module_errors! {
        /// The refusals of the module of the rules that stand in this one.
        pub enum Unready(kit_errors::codes::risk::Risk) {
            /// The silent run of a rule set is missing.
            RulesNotReady = RULES_NOT_READY, FailedPrecondition, No;
        }
    }
}

fn unreachable_staff() -> GeneralError {
    let after = Duration::from_secs(5);
    GeneralError::DependencyUnavailable { after }
}

pub(crate) async fn stored(tx: &mut Tx<'_>, release: RowId) -> Result<Release, Fault> {
    let ids = [release];
    let facts = tx.all::<Sealed>((&ids,)).await?;
    let members = tx.all::<SealedMembers>((&ids,)).await?;
    let signatures = tx.all::<Signatures>((&ids,)).await?;
    let found = releases(facts, members, signatures).into_iter().next();
    found.ok_or_else(|| Fault::Stopped(GeneralError::NotFound.into()))
}

fn authors(release: &Release) -> BTreeSet<&str> {
    let mut all: BTreeSet<&str> = release.members.iter().map(|m| m.author.as_str()).collect();
    all.insert(&release.preparer);
    all
}

impl Configuration {
    /// Whether these signatures hold over the release as it is stored now.
    fn holds_over(
        &self,
        release: &Release,
        before: &Documents,
        signatures: &[Signature],
    ) -> Result<bool, Fault> {
        let name = id(release.id)?.to_string();
        let content = release.content(&name, before);
        Ok(content.is_some_and(|content| {
            signed(self.reader.trust(), &content, &authors(release), signatures)
        }))
    }

    /// Whether the stored signatures still hold, before a release acts.
    pub(crate) async fn still_signed(
        &self,
        tx: &mut Tx<'_>,
        release: RowId,
        before: &Documents,
    ) -> Result<bool, Fault> {
        let found = stored(tx, release).await?;
        self.holds_over(&found, before, &found.signatures)
    }

    /// Whether a release may act at this time: not before the signed time, and a loosening not
    /// before the waiting time after its last signature.
    pub(crate) async fn may_act_at(
        &self,
        tx: &mut Tx<'_>,
        release: RowId,
        at: &str,
    ) -> Result<bool, Fault> {
        let found = stored(tx, release).await?;
        let at = Instant::parse(at).map_err(|_| Fault::Stopped(damaged(())))?;
        let at = at.unix_millis();
        let signed_time = found.not_before.is_some_and(|t| at >= t.unix_millis());
        let waited = found.effect != ConfigEffect::Loosens
            || waited(self.reader.trust(), &found.signatures).is_some_and(|w| at >= w);
        Ok(signed_time && waited)
    }

    /// The change that the signers will see: digest, effect and earliest time.
    async fn proposal(
        &self,
        tx: &mut Tx<'_>,
        release: RowId,
        seen: &kit_contract::Token,
        preparer: &str,
    ) -> Result<Proposal, Fault> {
        hold(tx).await?;
        let shown = self.release_of(tx, release).await?;
        if shown.etag != *seen {
            return Err(Fault::Stopped(GeneralError::ChangedMeanwhile.into()));
        }
        if shown.state != ConfigState::Checked {
            return Err(Fault::Stopped(ConfigError::VersionState.into()));
        }
        free(tx, release).await?;
        // Returning to earlier content needs no silent run (CFG-052).
        if !self.is_rollback(tx, release).await?
            && !tx.all::<Unsilent>((release,)).await?.is_empty()
        {
            let unready = Refused::of(unready::Unready::RulesNotReady);
            return Err(Fault::Stopped(Refusal::Passed(unready)));
        }
        let found = stored(tx, release).await?;
        let before = in_force(tx).await?;
        let documents = found
            .documents()
            .ok_or_else(|| Fault::Stopped(damaged(())))?;
        let effect = effect_of(&before, &documents);
        let wait = match effect {
            ConfigEffect::Loosens => self.reader.trust().loosen_wait(),
            _ => Duration::ZERO,
        };
        let not_before = i64::try_from(wait.as_millis())
            .ok()
            .and_then(|w| self.clock.now().unix_millis().checked_add(w))
            .and_then(|at| Instant::from_unix_millis(at).ok())
            .ok_or_else(|| Fault::Stopped(damaged(())))?;
        Ok(Proposal {
            content: Subject::Release(Content {
                release: id(release)?.to_string(),
                digest: crate::sign::digest_of(&found.members),
                not_before,
                effect,
            }),
            preparer: preparer.to_owned(),
        })
    }

    pub(crate) async fn propose(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Submit>,
        request: crate::SubmitRequest,
    ) -> Result<crate::SubmitResponse, Halt<ConfigError>> {
        let staff = admitted.principal().staff_id();
        let Some(staff) = staff.filter(|_| admitted.holds("wallet.config.edit")) else {
            return Err(Halt::from(Refusal::from(GeneralError::NotAllowed)));
        };
        let release = id(row(request.release_id)).map_err(Halt::from)?;
        let release = self
            .open_change(ctx, release, request.etag, &staff.to_string())
            .await?;
        Ok(crate::SubmitResponse { release })
    }

    /// Asks `staff` to open a change for a checked release and keeps its ID.
    pub(crate) async fn open_change(
        &self,
        ctx: &mut Context,
        release: kit_ids::ConfigVersionId,
        seen: kit_contract::Token,
        preparer: &str,
    ) -> Result<crate::ConfigRelease, Halt<ConfigError>> {
        let release = row(release);
        let tag = etag_number(&seen).map_err(Halt::from)?;
        let preparer = preparer.to_owned();
        let boundary = Boundary::new("config.OpenChange", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let proposal: Result<Proposal, Fault> = ctx
            .transaction_boxed(Cause::operation("config.Submit"), move |tx| {
                let (preparer, seen) = (preparer.clone(), seen.clone());
                Box::pin(async move { self.proposal(tx, release, &seen, &preparer).await })
            })
            .await;
        let proposal = halt(proposal)?;
        let Subject::Release(content) = proposal.content.clone() else {
            return Err(Halt::from(damaged(())));
        };
        let change = self.changes.prepare(proposal).await;
        let change = change.map_err(|_| Halt::from(Refusal::from(unreachable_staff())))?;
        let change = RowId::new(change.to_bytes());
        let (effect, not_before) = (word(content.effect), content.not_before.to_string());
        let boundary = Boundary::new("config.OpenChange", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let done: Result<_, Fault> = ctx
            .transaction_boxed(Cause::operation("config.Submit"), move |tx| {
                let not_before = not_before.clone();
                Box::pin(async move {
                    let params = (release, tag, change, effect, &*not_before);
                    let moved = tx.optional::<Submission>(params).await?;
                    if moved.is_none_or(|(tag,)| tag.is_none()) {
                        return Err(Fault::Stopped(GeneralError::ChangedMeanwhile.into()));
                    }
                    Ok(self.release_of(tx, release).await?)
                })
            })
            .await;
        halt(done)
    }

    /// Takes what `staff` says of every open change: signatures that hold make a release
    /// approved; a change that ended, or signatures that do not hold, return it to draft
    /// (CFG-043). Returns how many became approved. The clearings of emergency switches and
    /// the statements of activation are settled in the same call. A program calls it every
    /// few seconds.
    ///
    /// # Errors
    /// `WLT-0010` while `staff` does not answer, or the database.
    pub async fn collect(&self, ctx: &mut Context) -> Result<u32, Refusal<ConfigError>> {
        let open = ctx
            .read_boxed(|rx| Box::pin(rx.all::<OpenChanges>(())))
            .await
            .map_err(database)?;
        let mut approved = 0_u32;
        for (release, change, state) in open {
            let staff = StaffChangeId::from_bytes(*change.as_bytes()).map_err(damaged)?;
            let outcome = self.changes.outcome(staff).await;
            let outcome = outcome.map_err(|_| unreachable_staff())?;
            let signatures = match outcome {
                Outcome::Signed(signatures) if state == "checked" => Some(signatures),
                Outcome::Ended => None,
                Outcome::Signed(_) | Outcome::Open => continue,
            };
            let boundary = Boundary::new("config.Collect", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            let done: Result<bool, Fault> = ctx
                .transaction_boxed(Cause::operation("config.Submit"), move |tx| {
                    let signatures = signatures.clone();
                    Box::pin(self.settle(tx, release, change, signatures))
                })
                .await;
            match done {
                Ok(true) => approved = approved.saturating_add(1),
                Ok(false) => {}
                Err(Fault::Stopped(stop)) => return Err(stop),
                Err(Fault::Database(error)) => return Err(database(error)),
            }
        }
        self.collect_clearings(ctx).await?;
        self.collect_activations(ctx).await?;
        Ok(approved)
    }

    async fn settle(
        &self,
        tx: &mut Tx<'_>,
        release: RowId,
        change: RowId,
        signatures: Option<Vec<Signature>>,
    ) -> Result<bool, Fault> {
        hold(tx).await?;
        let found = stored(tx, release).await?;
        if found.change.map(|c| RowId::new(c.to_bytes())) != Some(change) {
            return Ok(false);
        }
        let before = in_force(tx).await?;
        let good = match &signatures {
            Some(signatures) => self.holds_over(&found, &before, signatures)?,
            None => false,
        };
        if !good {
            advance(tx, release, None, "draft", None).await?;
            return Ok(false);
        }
        let authors = authors(&found);
        for s in signatures.iter().flatten() {
            // A signature of an author never counts and is not kept.
            if authors.contains(s.signer.as_str()) {
                continue;
            }
            let at = s.signed_at.to_string();
            let params = (release, change, &*s.signer, &*s.key_id, &*s.bytes, &*at);
            tx.optional::<Approve>(params).await?;
        }
        let approved = advance(tx, release, None, "approved", None).await?;
        // Going back needs no third step: it acts as soon as it may (CFG-052).
        if approved && self.is_rollback(tx, release).await? {
            let waited = signatures
                .as_deref()
                .and_then(|s| waited(self.reader.trust(), s));
            let loosens = found.effect == ConfigEffect::Loosens;
            let at = self
                .clock
                .now()
                .unix_millis()
                .max(found.not_before.map_or(i64::MAX, Instant::unix_millis))
                .max(waited.filter(|_| loosens).unwrap_or(0));
            let at = Instant::from_unix_millis(at).map_err(|_| Fault::Stopped(damaged(())))?;
            advance(tx, release, None, "scheduled", Some(&at.to_string())).await?;
        }
        Ok(approved)
    }
}
