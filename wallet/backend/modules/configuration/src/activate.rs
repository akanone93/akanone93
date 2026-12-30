// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Scheduling and activation of releases (CFG-010 to 018). The time is that of the database.

use kit_contract::{Admitted, Code, Halt, Refusal};
use kit_db::{Cause, Context, DbError, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;

use crate::life::Fault;
use crate::module::{Configuration, Stop, code, damaged, database, etag_number, id, row};
use crate::queries::{Advance, Due, Hold, Members, Stale};
use crate::{
    ConfigActivatedVersion, ConfigActivationFailed, ConfigError, ConfigEvent, ConfigState,
    ConfigVersionActivated, LoadError, op,
};

/// Takes the lock under which the schedule changes, before any other lock.
pub(crate) async fn hold(tx: &mut Tx<'_>) -> Result<(), Fault> {
    tx.optional::<Hold>(()).await?;
    Ok(())
}

/// Moves a release; false where its state or tag has changed.
pub(crate) async fn advance(
    tx: &mut Tx<'_>,
    release: RowId,
    tag: Option<i64>,
    state: &str,
    at: Option<&str>,
) -> Result<bool, Fault> {
    let moved = tx.optional::<Advance>((release, tag, state, at)).await?;
    Ok(moved.is_some_and(|(tag,)| tag.is_some()))
}

/// The documents of a release whose base is replaced, and whether another version of one of
/// them is scheduled.
pub(crate) async fn conflicts(tx: &mut Tx<'_>, release: RowId) -> Result<(Vec<Code>, bool), Fault> {
    let mut outdated = Vec::new();
    let mut taken = false;
    for (kind, name, scheduled, stale) in tx.all::<Stale>((release,)).await? {
        taken |= scheduled;
        if stale {
            outdated.push(code(&format!("{kind}.{name}"))?);
        }
    }
    Ok((outdated, taken))
}

/// Refuses a release that would replace what it has not seen (CFG-015).
pub(crate) async fn free(tx: &mut Tx<'_>, release: RowId) -> Result<(), Fault> {
    let (differences, taken) = conflicts(tx, release).await?;
    let stop: Stop = if !differences.is_empty() {
        ConfigError::BaseOutdated { differences }.into()
    } else if taken {
        ConfigError::AlreadyScheduled.into()
    } else {
        return Ok(());
    };
    Err(Fault::Stopped(stop))
}

/// The end of an operation that acts, from the end of its transaction.
pub(crate) fn halt<T>(done: Result<T, Fault>) -> Result<T, Halt<ConfigError>> {
    match done {
        Ok(value) => Ok(value),
        Err(Fault::Stopped(stop)) => Err(stop.into()),
        Err(Fault::Database(error)) => Err(database(error).into()),
    }
}

/// Tells customers, through the module of messages, of a price change before its start.
async fn tell(
    tx: &mut Tx<'_>,
    release: RowId,
    at: &str,
    documents: Vec<String>,
) -> Result<(), Fault> {
    if documents.is_empty() {
        return Ok(());
    }
    let documents = documents
        .iter()
        .map(|document| code(document))
        .collect::<Result<Vec<_>, _>>()?;
    let event = crate::ConfigEvent::PriceChangeScheduled(crate::ConfigPriceChangeScheduled {
        release_id: id(release)?,
        effective_at: Instant::parse(at).map_err(damaged)?,
        documents,
    });
    kit_events::write(tx, id(release)?, &event).await?;
    Ok(())
}

impl Configuration {
    /// Of two calls with the same tag one takes effect; the other sees a changed release.
    pub(crate) async fn schedule(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Activate>,
        request: crate::ActivateRequest,
    ) -> Result<crate::ActivateResponse, Halt<ConfigError>> {
        // Who may only sign cannot start the operation.
        if !admitted.holds("wallet.config.activate") {
            return Err(Halt::from(Refusal::from(GeneralError::NotAllowed)));
        }
        let release = row(request.release_id);
        let tag = etag_number(&request.etag).map_err(Halt::from)?;
        let start = request.effective_at;
        let (at, seen) = (start.to_string(), request.etag);
        let boundary = Boundary::new("config.Schedule", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let done: Result<_, Fault> = ctx
            .transaction_boxed(Cause::operation("config.Activate"), move |tx| {
                let (at, seen) = (at.clone(), seen.clone());
                Box::pin(async move {
                    hold(tx).await?;
                    let found = self.release_of(tx, release).await?;
                    if found.etag != seen {
                        return Err(Fault::Stopped(GeneralError::ChangedMeanwhile.into()));
                    }
                    if found.state != ConfigState::Approved {
                        return Err(Fault::Stopped(ConfigError::VersionState.into()));
                    }
                    free(tx, release).await?;
                    if !self.may_act_at(tx, release, &at).await? {
                        return Err(Fault::Stopped(ConfigError::VersionState.into()));
                    }
                    let due = self.price_changes(tx, release, start).await?;
                    if !advance(tx, release, Some(tag), "scheduled", Some(&at)).await? {
                        return Err(Fault::Stopped(GeneralError::ChangedMeanwhile.into()));
                    }
                    tell(tx, release, &at, due).await?;
                    Ok(self.release_of(tx, release).await?)
                })
            })
            .await;
        halt(done).map(|release| crate::ActivateResponse { release })
    }

    /// What of a release needs notice to customers before `start`.
    async fn price_changes(
        &self,
        tx: &mut Tx<'_>,
        release: RowId,
        start: kit_ids::Instant,
    ) -> Result<Vec<String>, Fault> {
        let assessed = self.assess(tx, release).await;
        let assessed = assessed.map_err(Fault::Stopped)?;
        let (before, after) = (&assessed.before, &assessed.after);
        let due = self.notices_due(tx, release, before, after, start).await;
        due.map_err(Fault::Stopped)
    }

    /// Activates every release whose time is reached, each with all its versions or not at all,
    /// and returns how many became active. One that fails its checks returns to draft and is
    /// told as `config.activationFailed` (CFG-014). A program calls it every second.
    ///
    /// # Errors
    /// The database did not do the work; what is not done is done by the next call.
    pub async fn activate_due(&self, ctx: &mut Context) -> Result<u32, Refusal<ConfigError>> {
        let due = ctx
            .read_boxed(|rx| Box::pin(rx.all::<Due>(())))
            .await
            .map_err(database)?;
        let mut active = 0_u32;
        for (release,) in due {
            let boundary = Boundary::new("config.ActivateDue", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            let done: Result<bool, Fault> = ctx
                .transaction_boxed(Cause::operation("config.Activate"), move |tx| {
                    Box::pin(self.activate_one(tx, release))
                })
                .await;
            match done {
                Ok(true) => active = active.saturating_add(1),
                Ok(false) => {}
                Err(Fault::Stopped(stop)) => return Err(stop),
                Err(Fault::Database(error)) => return Err(database(error)),
            }
        }
        Ok(active)
    }

    async fn activate_one(&self, tx: &mut Tx<'_>, release: RowId) -> Result<bool, Fault> {
        hold(tx).await?;
        // Another instance may have been faster.
        if self.release_of(tx, release).await?.state != ConfigState::Scheduled {
            return Ok(false);
        }
        let assessed = self.assess(tx, release).await?;
        let unsigned = !self.still_signed(tx, release, &assessed.before).await?;
        let mut failed = Vec::new();
        for finding in assessed.found.iter().filter(|f| f.failed) {
            failed.push(code(finding.code)?);
        }
        if !conflicts(tx, release).await?.0.is_empty() {
            failed.push(code("base_outdated")?);
        }
        if unsigned {
            failed.push(code("signatures")?);
        }
        failed.dedup();
        if !failed.is_empty() {
            self.give_back(tx, release, failed).await?;
            return Ok(false);
        }
        if !advance(tx, release, None, "active", None).await? {
            return Ok(false);
        }
        let now = self.release_of(tx, release).await?;
        let mut versions = Vec::new();
        for (kind, name, _, _, _, version) in tx.all::<Members>((release,)).await? {
            versions.push(ConfigActivatedVersion {
                version_id: id(version)?,
                kind: code(&kind)?,
                name: code(&name)?,
            });
        }
        let event = ConfigEvent::VersionActivated(ConfigVersionActivated {
            release_id: id(release)?,
            snapshot_number: now.snapshot_number.unwrap_or_default(),
            versions,
        });
        kit_events::write(tx, id(release)?, &event).await?;
        Ok(true)
    }

    /// Returns a release to draft and tells why.
    async fn give_back(
        &self,
        tx: &mut Tx<'_>,
        release: RowId,
        check_codes: Vec<Code>,
    ) -> Result<(), Fault> {
        if advance(tx, release, None, "draft", None).await? {
            let event = ConfigEvent::ActivationFailed(ConfigActivationFailed {
                release_id: id(release)?,
                check_codes,
            });
            kit_events::write(tx, id(release)?, &event).await?;
        }
        Ok(())
    }

    /// What a program does before it serves its first request: releases whose time passed while
    /// it was stopped become active, then the newest snapshot is loaded (CFG-018).
    ///
    /// # Errors
    /// The database, or a snapshot that cannot be used; the program does not serve.
    pub async fn start_up(&self, ctx: &mut Context) -> Result<(), LoadError> {
        self.activate_due(ctx)
            .await
            .map_err(|_| LoadError::Database(DbError::Contention))?;
        self.reader.refresh(ctx).await?;
        if self.reader.snapshot().number == 0 {
            return Err(LoadError::Missing);
        }
        Ok(())
    }
}
