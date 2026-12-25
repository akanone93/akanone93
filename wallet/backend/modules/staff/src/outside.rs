// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What arrives without a request: reports of the staff directory and stop orders of the watch.
//! Both only take away.

use kit_contract::Refusal;
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{SessionId, StaffId};

use crate::changes::session_ended;
use crate::fault::{Fault, refusal};
use crate::module::{Core, id, staff_row};
use crate::queries::{AddProposal, EndSessions, LockPeople, PersonByRef, StoppedSessions};
use crate::{DirectoryReport, Outside, StaffError, StaffModule, StaffPersonState};

impl<O: Outside + 'static> StaffModule<O> {
    /// Takes the reports of the directory (STF-012, STF-013): a leaver or a suspended person
    /// loses every session at once, and something new only becomes a proposal. While the
    /// institution has switched the directory off, nothing of it counts. To be called at least
    /// every few seconds.
    ///
    /// # Errors
    /// `WLT-0010` if the directory or the database gives no clear answer.
    pub async fn follow_directory(&self, ctx: &mut Context) -> Result<(), Refusal<StaffError>> {
        let done = async {
            let reports = self.0.outside.reports().ok_or_else(Fault::unanswered)?;
            for report in reports {
                let core = std::sync::Arc::clone(&self.0);
                self.0.boundaries.step_boundary(Boundary::new(
                    "staff.outside",
                    "follow_directory 1",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::operation("staff.FollowDirectory"), move |tx| {
                    let (core, report) = (std::sync::Arc::clone(&core), report.clone());
                    Box::pin(async move { core.report(tx, &report).await })
                })
                .await?;
            }
            Ok::<_, Fault>(())
        };
        done.await.map_err(refusal)
    }

    /// Ends every session of a browser key or a security key that a stop order names. No
    /// setting switches this off. To be called at least every few seconds (STF-003).
    ///
    /// # Errors
    /// `WLT-0010` if the orders or the database give no clear answer.
    pub async fn follow_stops(&self, ctx: &mut Context) -> Result<(), Refusal<StaffError>> {
        let done = async {
            let stopped = self.0.outside.stopped().ok_or_else(Fault::unanswered)?;
            let stopped: Vec<Vec<u8>> = stopped.into_iter().map(Vec::from).collect();
            self.0.boundaries.step_boundary(Boundary::new(
                "staff.outside",
                "follow_stops 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("staff.FollowStops"), move |tx| {
                let stopped = stopped.clone();
                Box::pin(async move { end_stopped(tx, &stopped).await })
            })
            .await
        };
        done.await.map_err(refusal)
    }
}

async fn end_stopped(tx: &mut Tx<'_>, stopped: &[Vec<u8>]) -> Result<(), Fault> {
    let found = tx.all::<StoppedSessions>((stopped,)).await?;
    let persons: Vec<RowId> = found.iter().map(|(_, person)| *person).collect();
    tx.lock::<LockPeople>(&persons).await?;
    let sessions: Vec<RowId> = found.iter().map(|(session, _)| *session).collect();
    for (ended,) in tx.all::<EndSessions>((&sessions,)).await? {
        let person = found.iter().find(|(session, _)| *session == ended);
        let person = id(person.ok_or(Fault::Damaged)?.1, StaffId::from_bytes)?;
        let session = id(ended, SessionId::from_bytes)?;
        session_ended(tx, (person, session), "stopped").await?;
    }
    Ok(())
}

impl<O: Outside + 'static> Core<O> {
    async fn report(&self, tx: &mut Tx<'_>, report: &DirectoryReport) -> Result<(), Fault> {
        if !self.rules(tx).await?.set.directory {
            return Ok(());
        }
        let (entry, to) = match report {
            DirectoryReport::Left(entry) => (entry, StaffPersonState::Left),
            DirectoryReport::Suspended(entry) => (entry, StaffPersonState::Suspended),
            DirectoryReport::NewPerson(entry) => return self.propose(tx, "person", entry).await,
            DirectoryReport::NewRole(entry) => return self.propose(tx, "role", entry).await,
        };
        let Some((person,)) = tx.optional::<PersonByRef>((entry.as_str(),)).await? else {
            return Ok(());
        };
        let person = id(person, StaffId::from_bytes)?;
        tx.lock::<LockPeople>(&[staff_row(person)]).await?;
        let state = self.state_of(tx, person).await?;
        let to = match (state, to) {
            (StaffPersonState::Left, _) => return Ok(()),
            // An invited person who is suspended there must be invited again.
            (StaffPersonState::Invited, _) => StaffPersonState::Left,
            (_, to) => to,
        };
        self.take_away(tx, person, (to, "directory")).await
    }

    async fn propose(
        &self,
        tx: &mut Tx<'_>,
        kind: &str,
        entry: &kit_contract::Code,
    ) -> Result<(), Fault> {
        let row = RowId::new(SessionId::new(&*self.clock, &*self.random).to_bytes());
        tx.run::<AddProposal>((row, kind, entry.as_str())).await?;
        Ok(())
    }
}
