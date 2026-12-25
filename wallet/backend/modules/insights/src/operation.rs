// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keeping results fresh and recalculating them (`INS-070`, `INS-072`). Where the history cannot
//! be read, the last results stay with their time and the next pass tries again.

use kit_contract::Admitted;
use kit_db::{Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::once::Once;
use crate::queries::{Analysed, Due, Rebuild, Stale};
use crate::{
    Fault, InsightModule, InsightState, RecalculateRequest, RecalculateResponse, Synced, op,
};

/// The pages of history that an opened page reads at most; the job reads the rest.
const PAGE_STEPS: u32 = 2;
/// The pages that the job reads for one person in one pass.
const JOB_STEPS: u32 = 20;

/// What one pass of a job did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Passed {
    /// Persons whose results are up to date now.
    pub done: u32,
    /// Persons for whom a part did not answer; the next pass tries again.
    pub left: u32,
    /// Where the next pass goes on; absent after the last person.
    pub next: Option<String>,
}

fn next(rows: &[(String,)], limit: u32) -> Option<String> {
    let full = u32::try_from(rows.len()).is_ok_and(|n| n >= limit);
    rows.last().filter(|_| full).map(|row| row.0.clone())
}

fn party(text: &str) -> Result<PartyId, Fault> {
    PartyId::parse(text).map_err(|_| Fault::Damaged("party"))
}

impl InsightModule {
    fn interval(&self) -> Result<i32, Fault> {
        i32::try_from(self.settings.sync_interval_seconds).map_err(|_| Fault::Damaged("setting"))
    }

    /// A page was opened: results older than `insight.syncInterval` are brought up to date
    /// first. Where that fails, the page shows the last results.
    pub(crate) async fn freshen(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        let (id, within) = (party.to_string(), self.interval()?);
        let stale = ctx
            .read_boxed(|rx| {
                let id = id.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<Stale>((&id, within)).await?) })
            })
            .await?;
        if stale.is_some_and(|row| row.0) {
            let _ = self.sync(ctx, party, PAGE_STEPS).await;
        }
        Ok(())
    }

    /// The job of every `insight.syncInterval`: reads the history of every person whose
    /// results are older. `after` is the `next` of the pass before.
    ///
    /// # Errors
    /// The list of persons could not be read.
    pub async fn sync_due(
        &self,
        ctx: &mut Context,
        after: Option<&str>,
        limit: u32,
    ) -> Result<Passed, Fault> {
        let (after, within) = (after.unwrap_or_default().to_owned(), self.interval()?);
        let rows = ctx
            .read_boxed(|rx| {
                let after = after.clone();
                Box::pin(async move {
                    let params = (&*after, within, i64::from(limit));
                    Ok::<_, Fault>(rx.all::<Due>(params).await?)
                })
            })
            .await?;
        let mut passed = Passed {
            next: next(&rows, limit),
            ..Passed::default()
        };
        for (id,) in rows {
            match self.sync(ctx, party(&id)?, JOB_STEPS).await {
                Ok(Synced::Complete) => passed.done = passed.done.saturating_add(1),
                _ => passed.left = passed.left.saturating_add(1),
            }
        }
        Ok(passed)
    }

    /// The daily job: a new forecast, warning and tip for every person whose results are
    /// ready (`INS-042`).
    ///
    /// # Errors
    /// The list of persons could not be read.
    pub async fn renew_all(
        &self,
        ctx: &mut Context,
        after: Option<&str>,
        limit: u32,
    ) -> Result<Passed, Fault> {
        let after = after.unwrap_or_default().to_owned();
        let rows = ctx
            .read_boxed(|rx| {
                let after = after.clone();
                Box::pin(async move {
                    let params = (&*after, i64::from(limit));
                    Ok::<_, Fault>(rx.all::<Analysed>(params).await?)
                })
            })
            .await?;
        let mut passed = Passed {
            next: next(&rows, limit),
            ..Passed::default()
        };
        for (id,) in rows {
            match self.renew(ctx, party(&id)?).await {
                Ok(()) => passed.done = passed.done.saturating_add(1),
                Err(_) => passed.left = passed.left.saturating_add(1),
            }
        }
        Ok(passed)
    }

    /// `insight.Recalculate`: the person's results are built again from the whole history,
    /// only while the person's consent holds.
    pub(crate) async fn rebuild(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::Recalculate>,
        request: &RecalculateRequest,
    ) -> Result<RecalculateResponse, Fault> {
        let party = request.party_id;
        let number = self.gate_change("insight.Recalculate", tx, party).await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        self.boundaries.step_boundary(Boundary::new(
            "insight.Recalculate",
            "rebuild",
            Moment::BeforeChange,
        ));
        let id = party.to_string();
        let done = tx.optional::<Rebuild>((&id, number)).await?;
        if done != Some((true,)) {
            return Err(Fault::no_consent());
        }
        let answer = RecalculateResponse {
            party_id: party,
            state: InsightState::Building,
        };
        once.keep(tx, (&id, number), &answer).await?;
        Ok(answer)
    }
}
