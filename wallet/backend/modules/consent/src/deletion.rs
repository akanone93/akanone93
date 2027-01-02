// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Deletion of the account (CNS-050 to 054). The request waits until the account is closed;
//! then each module deletes what no law needs, and when the last period has ended the rest
//! goes and a certificate is recorded. A hold, open money or an unknown answer stops it.

use kit_flow::{Boundary, Moment};
use std::collections::BTreeSet;
use std::time::Duration;

use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{ConsentId, PartyId};

use crate::fault::{Fault, read};
use crate::jobs::alert;
use crate::module::{ConsentModule, cause};
use crate::once::row_of;
use crate::privacy::Stored;
use crate::queries::{
    AccountClosed, AddDeletion, Certify, CloseAccountRow, Covered, EndParty, HeldCases, HoldGate,
    KeepList, LockRequest, NoteUnneeded, OpenDeletion, Preview, PutStep, StepsDone, TakeDeletions,
};
use crate::retention::bounded;
use crate::{
    CATEGORIES, ConsentDataErased, ConsentErasureStarted, ConsentError, ConsentEvent,
    ConsentPrivacyRequest, Holders, PreviewDeletionResponse,
};

/// How many deletions one call works on.
const PAGE: i32 = 100;
/// More held cases than one question can name; then nothing is deleted.
pub(crate) const CASES: usize = 1000;
const WAITING: &str = "waiting until the account is closed";
const KEPT_BY_LAW: &str = "data is kept by law";

/// One deletion that waits for work.
struct Work {
    request: String,
    party: PartyId,
    stage: String,
}

impl ConsentModule {
    pub(crate) async fn preview(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<PreviewDeletionResponse, Fault> {
        let party = party.to_string();
        let found = ctx
            .read_boxed(|rx| {
                let party = &party;
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<Preview>((&**party,)).await?) })
            })
            .await?;
        let json = found.and_then(|(json,)| json);
        // Without complete rules nobody can say what would be kept.
        read(&json.ok_or(ConsentError::RetentionIncomplete)?)
    }

    /// CNS-051: the approved deletion is announced and then waits.
    pub(crate) async fn begin_erasure(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        party: PartyId,
    ) -> Result<(), Fault> {
        let text = party.to_string();
        tx.run::<AddDeletion>((id, &text)).await?;
        self.move_to(tx, id, "running", None, None).await?;
        let held = tx.optional::<Covered>((&text,)).await?;
        let reason = match held {
            Some((false,)) => WAITING,
            _ => KEPT_BY_LAW,
        };
        self.move_to(tx, id, "waiting", None, Some(reason)).await?;
        let stored = self.stored(tx, id).await?.request;
        let event = ConsentEvent::ErasureStarted(ConsentErasureStarted {
            request_id: stored.id,
            party_id: party,
        });
        kit_events::write(tx, party, &event).await?;
        Ok(())
    }

    /// Staff start a deletion of a checked person; a hold refuses it (`WLT-1511`).
    pub(crate) async fn run_erasure(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        stored: &Stored,
    ) -> Result<(), Fault> {
        if stored.state != "identity_confirmed" {
            return Err(ConsentError::IllegalStateChange.into());
        }
        let party = stored.request.party_id;
        let held = tx.optional::<Covered>((&party.to_string(),)).await?;
        if held != Some((false,)) {
            return Err(ConsentError::HoldActive.into());
        }
        self.begin_erasure(tx, id, party).await
    }

    /// Refuses to give up a deletion once the account is closed.
    pub(crate) async fn still_open(&self, tx: &mut Tx<'_>, id: &str) -> Result<(), Fault> {
        let closed = tx.optional::<AccountClosed>((id,)).await?;
        if closed == Some((true,)) {
            return Err(ConsentError::IllegalStateChange.into());
        }
        Ok(())
    }

    /// CNS-052: the account is closed; every consent ends and the deletion goes on.
    pub(crate) async fn closed(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
    ) -> Result<Option<ConsentPrivacyRequest>, Fault> {
        // The report alone is not believed: `onboarding` must say so itself.
        if self.ports.relationship_closed(party) != Some(true) {
            return Err(ConsentError::IllegalStateChange.into());
        }
        let text = party.to_string();
        let Some((id,)) = tx.optional::<OpenDeletion>((&text,)).await? else {
            return Ok(None);
        };
        let row = row_of(&id).ok_or(Fault::Damaged("request"))?;
        tx.lock::<LockRequest>(&[row]).await?;
        let stored = self.stored(tx, &id).await?;
        // A request that staff have not run yet is not approved.
        if stored.state != "waiting" || tx.run::<CloseAccountRow>((&id,)).await? == 0 {
            return Ok(Some(stored.request));
        }
        for (record,) in tx.all::<EndParty>((&text,)).await? {
            self.told_withdrawn(tx, &read(&record)?).await?;
        }
        self.move_to(tx, &id, "running", None, None).await?;
        Ok(Some(self.stored(tx, &id).await?.request))
    }

    /// Goes on with every deletion that can go on. The program calls it again and again; a
    /// call that was stopped is made good by the next one.
    ///
    /// # Errors
    ///
    /// The database did not do the work; what was not done stays to be done.
    pub async fn erase(
        &self,
        ctx: &mut Context,
        holders: &dyn Holders,
    ) -> Result<(), GeneralError> {
        self.erase_all(ctx, holders)
            .await
            .map_err(|_| GeneralError::DependencyUnavailable {
                after: Duration::from_secs(1),
            })
    }

    async fn erase_all(&self, ctx: &mut Context, holders: &dyn Holders) -> Result<(), Fault> {
        let lease = self.ports.settings().retention_lease.as_millis();
        let lease = i64::try_from(lease).unwrap_or(i64::MAX);
        self.boundaries.step_boundary(Boundary::new(
            "consent.deletion",
            "erase_all 1",
            Moment::BeforeChange,
        ));
        let taken = ctx
            .transaction_boxed(cause("consent.Erase"), |tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.all::<TakeDeletions>((lease, PAGE)).await?) },
                )
            })
            .await?;
        for (request, party, stage) in taken {
            let party = party.parse().map_err(|_| Fault::Damaged("party"))?;
            let work = Work {
                request,
                party,
                stage,
            };
            self.erase_one(ctx, holders, &work).await?;
        }
        Ok(())
    }

    /// What is done already, what must be kept, and whether anything may be deleted now.
    async fn ready(
        &self,
        ctx: &mut Context,
        work: &Work,
    ) -> Result<Option<(BTreeSet<(String, String)>, Vec<String>)>, Fault> {
        // CNS-051: money, a loan or a dispute, known or not, stops the deletion.
        if self.ports.open_matters(work.party) != Some(false) {
            return Ok(None);
        }
        self.boundaries.step_boundary(Boundary::new(
            "consent.deletion",
            "ready 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.Erase"), |tx| {
            Box::pin(self.ready_in(tx, work))
        })
        .await
    }

    async fn ready_in(
        &self,
        tx: &mut Tx<'_>,
        work: &Work,
    ) -> Result<Option<(BTreeSet<(String, String)>, Vec<String>)>, Fault> {
        // CNS-051: money, a loan or a dispute, known or not, stops the deletion.
        if self.ports.open_matters(work.party) != Some(false) {
            return Ok(None);
        }
        let party = work.party.to_string();
        if tx.optional::<Covered>((&party,)).await? != Some((false,)) {
            return Ok(None);
        }
        // CNS-063: a hold on a case covers those whom the case concerns, known or not.
        let cases = tx.all::<HeldCases>(()).await?;
        let cases: Vec<String> = cases.into_iter().map(|(case,)| case).collect();
        let free = cases.is_empty()
            || (cases.len() <= CASES
                && self.ports.cases_concern(work.party, &cases) == Some(false));
        if !free {
            return Ok(None);
        }
        let rules = tx.all::<KeepList>(()).await?;
        if rules.len() != CATEGORIES.len() {
            return Ok(None);
        }
        let done = tx.all::<StepsDone>((&work.request,)).await?;
        let keep = rules.into_iter().filter(|(_, kept)| *kept);
        Ok::<_, Fault>(Some((
            done.into_iter().collect(),
            keep.map(|(category, _)| category).collect(),
        )))
    }

    async fn erase_one(
        &self,
        ctx: &mut Context,
        holders: &dyn Holders,
        work: &Work,
    ) -> Result<(), Fault> {
        let Some((done, _)) = self.ready(ctx, work).await? else {
            return Ok(());
        };
        let end = work.stage == "end";
        let modules: BTreeSet<String> = CATEGORIES
            .iter()
            .flat_map(|category| holders.modules(category))
            .collect();
        let mut steps: Vec<(&str, String)> = Vec::new();
        if end {
            steps.push(("party", "parties".to_owned()));
            steps.push(("media", "messages".to_owned()));
        }
        let step = if end { "rest" } else { "unneeded" };
        steps.extend(modules.into_iter().map(|module| (step, module)));
        let mut complete = true;
        for (step, module) in steps {
            if done.contains(&(step.to_owned(), module.clone())) {
                continue;
            }
            let Some(ok) = self.step(ctx, holders, work, (step, &module)).await? else {
                return Ok(());
            };
            complete &= ok;
        }
        if complete {
            self.conclude(ctx, work).await?;
        }
        Ok(())
    }

    /// One step, in one transaction with its call. A hold or a dispute may have come while
    /// another module was deleting, and another program may have done this step: both are read
    /// anew, and a hold that is placed during the call waits until it is made (`CNS-063`).
    /// Nothing if the deletion has to stop here; else whether the step is done.
    async fn step(
        &self,
        ctx: &mut Context,
        holders: &dyn Holders,
        work: &Work,
        (step, module): (&str, &str),
    ) -> Result<Option<bool>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "consent.deletion",
            "step 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.Erase"), |tx| {
            Box::pin(async move {
                tx.optional::<HoldGate>(()).await?;
                let Some((done, mut keep)) = self.ready_in(tx, work).await? else {
                    return Ok::<_, Fault>(None);
                };
                if done.contains(&(step.to_owned(), module.to_owned())) {
                    return Ok(Some(true));
                }
                if work.stage == "end" {
                    keep.clear();
                }
                let call = match step {
                    "party" => holders.erase_party(work.party),
                    "media" => holders.delete_media(work.party),
                    _ => holders.delete_party(module, work.party, &keep),
                };
                let ok = bounded(call).await;
                let state = if ok { "done" } else { "failed" };
                tx.run::<PutStep>((&*work.request, step, module, state))
                    .await?;
                if !ok {
                    // CNS-053: staff are told and no certificate is made.
                    alert(tx, "erasure_failed", &work.request).await?;
                }
                Ok(Some(ok))
            })
        })
        .await
    }

    /// Fixes what is kept, or records the certificate.
    async fn conclude(&self, ctx: &mut Context, work: &Work) -> Result<(), Fault> {
        let certificate = RowId::new(ConsentId::new(&*self.clock, &*self.random).to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "consent.deletion",
            "conclude 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.Erase"), |tx| {
            Box::pin(async move {
                let id = work.request.as_str();
                let row = row_of(id).ok_or(Fault::Damaged("request"))?;
                tx.lock::<LockRequest>(&[row]).await?;
                if work.stage != "end" {
                    tx.optional::<NoteUnneeded>((id,)).await?;
                    // CNS-052: what can go now is gone within the deadline of the request.
                    if self.stored(tx, id).await?.state == "running" {
                        self.move_to(tx, id, "finished", None, None).await?;
                    }
                    return Ok(());
                }
                if tx.optional::<Certify>((id, certificate)).await?.is_some() {
                    let stored = self.stored(tx, id).await?.request;
                    let certificate = stored.certificate_id.ok_or(Fault::Damaged("certificate"))?;
                    let event = ConsentEvent::DataErased(ConsentDataErased {
                        party_id: work.party,
                        certificate_id: certificate,
                    });
                    kit_events::write(tx, work.party, &event).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
