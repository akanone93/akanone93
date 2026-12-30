// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A held movement that nobody decided in time is rejected (`RSK-095`). A payment that a
//! screening holds is left alone: time never releases or returns it.

use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::MovementId;

use crate::cases::{self, case_id};
use crate::fault::Fault;
use crate::queries::{DecideSystem, HeldOverdue};
use crate::{RiskCaseResult, RiskEvent, RiskModule, RiskMovementCause, RiskMovementRejected};

async fn reject(tx: &mut Tx<'_>, id: RowId) -> Result<(), Fault> {
    // Somebody may have decided it since it was listed; then nothing is done.
    let Some(case) = cases::lock_row(tx, id).await? else {
        return Ok(());
    };
    if tx.run::<DecideSystem>((id, "reject", "deadline")).await? == 0 {
        return Ok(());
    }
    let result = Some(RiskCaseResult::Reject);
    cases::closed(tx, id, "held_movement", &case.subject, result).await?;
    let event = RiskEvent::MovementRejected(RiskMovementRejected {
        movement_id: MovementId::parse(&case.subject).map_err(|_| Fault::Damaged)?,
        case_id: case_id(id)?,
        cause: RiskMovementCause::Deadline,
    });
    kit_events::write(tx, &case.subject, &event).await?;
    Ok(())
}

impl RiskModule {
    pub(crate) async fn reject_overdue(&self, ctx: &mut Context) -> Result<(), Fault> {
        let most = i64::from(self.ports.settings().upkeep_batch);
        let due = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.all::<HeldOverdue>((most,)).await.map_err(Fault::from) })
            })
            .await?;
        for (id,) in due {
            self.boundaries.step_boundary(Boundary::new(
                "risk.due",
                "reject_overdue 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("risk.RejectOverdue"), |tx| {
                Box::pin(reject(tx, id))
            })
            .await?;
        }
        Ok(())
    }
}
