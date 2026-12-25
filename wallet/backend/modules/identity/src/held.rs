// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A step that `risk` holds and that is no recovery: staff find it as a job of the queue
//! `recovery_review` (identity.md §14). Nothing is trusted by it.

use kit_db::{Cause, Context, Reason};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::SessionId;
use kit_jobs::Plan;

use crate::Storage;
use crate::module::Fault;

const HELD: Plan = Plan::new("identity.RecoveryReview");

/// Puts the sign-in into the queue, once.
pub(crate) async fn for_review(
    bounds: &Boundaries,
    ctx: &mut Context,
    session: SessionId,
) -> Result<(), Fault> {
    bounds.step_boundary(Boundary::new(
        "identity.held",
        "for_review 1",
        Moment::BeforeChange,
    ));
    ctx.transaction_boxed(Cause::operation("identity.CompleteSignIn"), |tx| {
        Box::pin(async move {
            let id = session.to_bytes();
            let reason = Reason::new("risk_hold");
            kit_jobs::report(tx, Storage, &HELD, session, &id, reason).await?;
            Ok::<_, Fault>(())
        })
    })
    .await
}
