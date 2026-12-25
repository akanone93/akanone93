// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work of a waiting recovery: the person is told again at half of the time, and at its end
//! the recovery goes on (`IDN-101`).

use kit_db::{At, Cause, Context, Tx};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{ApprovalId, Instant};
use kit_jobs::{Job, Plan, Running, Task, Trouble};
use pin::PinApi;

use crate::module::{Fault, Outside, SignIn};
use crate::recovery::read;
use crate::{IdentityEvent, IdentityRecoveryState as State, IdentityRecoveryWaiting};

const HALF: Plan = Plan::new("identity.RecoveryHalf").with_attempts(u32::MAX);
const FINISH: Plan = Plan::new("identity.RecoveryFinish").with_attempts(u32::MAX);
const DUE: Plan = Plan::new("identity.RecoveryDue").with_attempts(u32::MAX);
const NOT_YET: kit_db::Reason = kit_db::Reason::new("not_yet");

/// Stores both jobs in the transaction that starts the waiting time.
pub(crate) async fn wait_later(
    tx: &mut Tx<'_>,
    id: ApprovalId,
    (wait, until): (i32, Instant),
) -> Result<(), Fault> {
    let before = i64::from(wait).saturating_mul(500);
    let half = until.unix_millis().saturating_sub(before);
    let half = Instant::from_unix_millis(half).map_err(|_| Fault::damaged())?;
    kit_jobs::add(tx, crate::Storage, &HALF, id, &[], At(half)).await?;
    kit_jobs::add(tx, crate::Storage, &DUE, id, &[], At(until)).await?;
    Ok(())
}

/// Stores the job that finishes a completion, in the transaction that marks it. Every mark has
/// its own job: one that is done is not run again.
pub(crate) async fn finish_later(
    tx: &mut Tx<'_>,
    (id, mark): (ApprovalId, &str),
    due: Instant,
) -> Result<(), Fault> {
    let key = format!("{id}.{mark}");
    kit_jobs::add(tx, crate::Storage, &FINISH, key, &[], At(due)).await?;
    Ok(())
}

fn id_of(task: &Task) -> Result<ApprovalId, Fault> {
    let id = task.key().split('.').next().unwrap_or_default();
    ApprovalId::parse(id).map_err(|_| Fault::damaged())
}

/// Tells again that the recovery waits, unless it has ended meanwhile.
pub(crate) struct Half(pub(crate) Boundaries);

impl Half {
    async fn tell_again(bounds: &Boundaries, ctx: &mut Context, task: &Task) -> Result<(), Fault> {
        let id = id_of(task)?;
        bounds.step_boundary(Boundary::new(
            "identity.recovery_jobs",
            "tell_again 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(HALF.name()), |tx| {
            Box::pin(async move {
                let found = read(tx, id).await?;
                if let Some(found) = found.filter(|found| found.state == State::Waiting)
                    && let (Some(person), Some(until)) = (found.party, found.wait_until)
                {
                    let event = IdentityRecoveryWaiting {
                        approval_id: id,
                        party_id: person,
                        case: found.case,
                        wait_until: until,
                    };
                    let event = IdentityEvent::RecoveryWaiting(event);
                    kit_events::write(tx, id.to_string(), &event).await?;
                }
                Ok::<_, Fault>(task.finish(tx, crate::Storage).await?)
            })
        })
        .await
    }
}

impl Job for Half {
    fn plan(&self) -> &Plan {
        &HALF
    }

    fn run<'a>(&'a self, ctx: &'a mut Context, task: &'a Task) -> Running<'a> {
        Box::pin(async move {
            let done = Self::tell_again(&self.0, ctx, task).await;
            done.map_err(|_| Trouble::Again(NOT_YET))
        })
    }
}

/// Takes the recovery on when its waiting time is over.
pub(crate) struct Due<'a, P, O>(pub(crate) &'a SignIn<P, O>);

impl<P, O> Due<'_, P, O>
where
    P: PinApi<Store = kit_contract::NoStore> + Send + Sync,
    O: Outside,
{
    async fn go_on(&self, ctx: &mut Context, task: &Task) -> Result<bool, Fault> {
        let id = id_of(task)?;
        let deadline = At(self.0.clock.now())
            .later(core::time::Duration::from_secs(30))
            .0;
        self.0.advance(ctx, id, deadline).await?;
        // The database's clock says when the time is over.
        if self.0.recovery(ctx, id).await?.state == State::Waiting {
            return Ok(false);
        }
        self.0.boundaries.step_boundary(Boundary::new(
            "identity.recovery_jobs",
            "go_on 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(DUE.name()), |tx| {
            Box::pin(async move { Ok::<_, Fault>(task.finish(tx, crate::Storage).await?) })
        })
        .await?;
        Ok(true)
    }
}

impl<P, O> Job for Due<'_, P, O>
where
    P: PinApi<Store = kit_contract::NoStore> + Send + Sync,
    O: Outside,
{
    fn plan(&self) -> &Plan {
        &DUE
    }

    fn run<'a>(&'a self, ctx: &'a mut Context, task: &'a Task) -> Running<'a> {
        Box::pin(async move {
            match self.go_on(ctx, task).await {
                Ok(true) => Ok(()),
                _ => Err(Trouble::Again(NOT_YET)),
            }
        })
    }
}

/// Finishes a completion that was marked, also after a stop of the program.
pub(crate) struct Finish<'a, P, O>(pub(crate) &'a SignIn<P, O>);

impl<P, O> Finish<'_, P, O>
where
    P: PinApi<Store = kit_contract::NoStore> + Send + Sync,
    O: Outside,
{
    async fn finish(&self, ctx: &mut Context, task: &Task) -> Result<(), Fault> {
        let id = id_of(task)?;
        let deadline = At(self.0.clock.now())
            .later(core::time::Duration::from_secs(30))
            .0;
        self.0.finish_recovery(ctx, id, deadline).await?;
        self.0.boundaries.step_boundary(Boundary::new(
            "identity.recovery_jobs",
            "finish 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job(FINISH.name()), |tx| {
            Box::pin(async move { Ok::<_, Fault>(task.finish(tx, crate::Storage).await?) })
        })
        .await
    }
}

impl<P, O> Job for Finish<'_, P, O>
where
    P: PinApi<Store = kit_contract::NoStore> + Send + Sync,
    O: Outside,
{
    fn plan(&self) -> &Plan {
        &FINISH
    }

    fn run<'a>(&'a self, ctx: &'a mut Context, task: &'a Task) -> Running<'a> {
        Box::pin(async move {
            let done = self.finish(ctx, task).await;
            done.map_err(|_| Trouble::Again(NOT_YET))
        })
    }
}
