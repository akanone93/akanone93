// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The end of a consent and the deletion of the results (`INS-003`, `INS-004`). The end is one
//! transaction after which nothing is written or read; the deletion follows and is resumed by
//! [`InsightModule::sweep`] until it is done.

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{ConsentId, Instant, PartyId};

use crate::gate::Standing;
use crate::queries::{Begin, End, Erase, OpenStatuses};
use crate::{Fault, InsightEvent, InsightModule, InsightResultsDeleted};

/// What one pass of the sweep did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Swept {
    /// Analyses that were deleted in this pass.
    pub deleted: u32,
    /// Deletions that failed and stay due.
    pub failed: u32,
    /// Where the next pass goes on; absent after the last person.
    pub next: Option<String>,
}

impl InsightModule {
    /// `consent.given` for `insights`: opens the analysis where the consent holds now. A
    /// record that has ended is not opened again.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn consent_given(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        match self.standing("insight.ConsentGiven", party).await {
            Standing::Allowed(record) => self.begin(ctx, party, record).await.map(|_| ()),
            Standing::Ended | Standing::Refused => Ok(()),
        }
    }

    /// Opens the analysis under this record. The number of the consent, or nothing while an
    /// older analysis is still to be deleted or the record has ended.
    pub(crate) async fn begin(
        &self,
        ctx: &mut Context,
        party: PartyId,
        record: ConsentId,
    ) -> Result<Option<i64>, Fault> {
        let (id, record) = (party.to_string(), record.to_string());
        self.boundaries.step_boundary(Boundary::new(
            "insight.ConsentGiven",
            "begin",
            Moment::BeforeChange,
        ));
        let (outcome, number) = ctx
            .transaction_boxed(Cause::operation("insight.ConsentGiven"), |tx| {
                let (id, record) = (id.clone(), record.clone());
                Box::pin(async move {
                    let done = tx.optional::<Begin>((&id, &record)).await?;
                    done.ok_or(Fault::Damaged("answer"))
                })
            })
            .await?;
        match outcome.as_str() {
            "OPEN" => Ok(Some(number)),
            "ENDED" | "ERASING" => Ok(None),
            // Another record is open: it ended without this module hearing of it.
            "OTHER" => {
                self.end(ctx, party, None).await?;
                Ok(None)
            }
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    /// `consent.withdrawn` or `consent.expired` of `insights`, with its record, or the party
    /// closed or erased, without one: stops every use at once and deletes the results. An
    /// older record than the open one changes nothing but is remembered.
    ///
    /// # Errors
    /// The database did not do the work; the sweep resumes what is due.
    pub async fn consent_ended(
        &self,
        ctx: &mut Context,
        party: PartyId,
        record: Option<ConsentId>,
    ) -> Result<(), Fault> {
        if self.end(ctx, party, record).await? {
            self.erase(ctx, party).await?;
        }
        Ok(())
    }

    async fn end(
        &self,
        ctx: &mut Context,
        party: PartyId,
        record: Option<ConsentId>,
    ) -> Result<bool, Fault> {
        let id = party.to_string();
        let record = record.map(|record| record.to_string());
        let within = i32::try_from(self.settings.erase_within_seconds)
            .map_err(|_| Fault::Damaged("setting"))?;
        self.boundaries.step_boundary(Boundary::new(
            "insight.ConsentEnded",
            "end",
            Moment::BeforeChange,
        ));
        let due = ctx
            .transaction_boxed(Cause::operation("insight.ConsentEnded"), |tx| {
                let (id, record) = (id.clone(), record.clone());
                Box::pin(async move {
                    let done = tx.optional::<End>((&id, record.as_deref(), within)).await?;
                    done.ok_or(Fault::Damaged("answer"))
                })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "insight.ConsentEnded",
            "end",
            Moment::AfterChange,
        ));
        Ok(due.0)
    }

    /// Deletes the results of an ended consent and publishes `insight.resultsDeleted` with the
    /// same commit. False where nothing is due.
    async fn erase(&self, ctx: &mut Context, party: PartyId) -> Result<bool, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "insight.Erase",
            "delete",
            Moment::BeforeChange,
        ));
        let done = ctx
            .transaction_boxed(Cause::operation("insight.Erase"), |tx| {
                Box::pin(async move {
                    let id = party.to_string();
                    let done = tx.optional::<Erase>((&id,)).await?;
                    let done = done.ok_or(Fault::Damaged("answer"))?.0;
                    if done {
                        let event =
                            InsightEvent::ResultsDeleted(InsightResultsDeleted { party_id: party });
                        kit_events::write(tx, &id, &event).await?;
                    }
                    Ok::<_, Fault>(done)
                })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "insight.Erase",
            "delete",
            Moment::AfterChange,
        ));
        Ok(done)
    }

    /// The job that resumes deletions, alerts staff when one is near its time, and ends the
    /// analyses whose consent no longer holds although no event said so. `after` is the
    /// `next` of the pass before.
    ///
    /// # Errors
    /// The list of analyses could not be read.
    pub async fn sweep(
        &self,
        ctx: &mut Context,
        after: Option<&str>,
        limit: u32,
    ) -> Result<Swept, Fault> {
        let after = after.unwrap_or_default().to_owned();
        let near = i32::try_from(self.settings.erase_within_seconds / 4)
            .map_err(|_| Fault::Damaged("setting"))?;
        let rows = ctx
            .read_boxed(|rx| {
                let after = after.clone();
                Box::pin(async move {
                    let params = (&*after, near, i64::from(limit));
                    Ok::<_, Fault>(rx.all::<OpenStatuses>(params).await?)
                })
            })
            .await?;
        let mut swept = Swept::default();
        if u32::try_from(rows.len()).is_ok_and(|n| n >= limit) {
            swept.next = rows.last().map(|row| row.0.clone());
        }
        for (party, state, _, due, is_near) in rows {
            let party = PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?;
            if state == "erasing" {
                self.resume(ctx, party, due.filter(|_| is_near), &mut swept)
                    .await;
            } else if self.standing("insight.Sweep", party).await == Standing::Ended
                && self.end(ctx, party, None).await?
            {
                self.resume(ctx, party, None, &mut swept).await;
            }
        }
        Ok(swept)
    }

    /// One deletion of the sweep. `due` is given where its time is near: staff is told first,
    /// whether the deletion then succeeds or not.
    async fn resume(
        &self,
        ctx: &mut Context,
        party: PartyId,
        due: Option<String>,
        swept: &mut Swept,
    ) {
        if let Some(due) = due.and_then(|due| Instant::parse(&due).ok()) {
            self.boundaries.step_boundary(Boundary::new(
                "insight.Sweep",
                "alert",
                Moment::BeforeChange,
            ));
            // An alert that does not arrive is repeated by the next pass.
            let _ = self.others.erasure_late(party, due).await;
        }
        match self.erase(ctx, party).await {
            Ok(true) => swept.deleted = swept.deleted.saturating_add(1),
            Ok(false) => {}
            Err(_) => swept.failed = swept.failed.saturating_add(1),
        }
    }
}
