// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What makes staff look at an outlet (AGT-110, AGT-111).

use kit_db::{At, Cause, Context, DbError};
use kit_flow::{Boundary, Moment};
use kit_ids::OutletId;

use crate::fault::Fault;
use crate::queries::{Supervise, VisitsDue};
use crate::{AgentModule, Answer, Outside, Unanswered, Values};

impl<O: Outside> AgentModule<O> {
    /// Notes a complaint about an outlet, as `support` says it, for supervision.
    ///
    /// # Errors
    /// Where the database does not answer or does not know the outlet.
    pub async fn complaint(&self, ctx: &mut Context, outlet: OutletId) -> Answer<()> {
        let done = self.signal(ctx, "complaint", &outlet.to_string()).await;
        done.map_err(|_| Unanswered)
    }

    /// Puts what is above a threshold, and what waits for a visit, among the errands.
    pub(crate) async fn supervise(&self, ctx: &mut Context, values: &Values) -> Result<(), Fault> {
        let s = values.supervision;
        let thresholds = serde_json::json!({
            "inactive_days": s.inactive_days, "failed_code_percent": s.failed_code_percent,
            "failed_code_minimum": s.failed_code_minimum, "complaints": s.complaints,
            "distance_refusals": s.distance_refusals, "outside_hours": s.outside_hours,
            "round_trips": s.round_trips,
        })
        .to_string();
        let now = At(self.clock.now());
        let (offset, interval) = (values.utc_offset_seconds, values.visit_interval_seconds);
        self.boundaries.step_boundary(Boundary::new(
            "agent.Tend",
            "supervise",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
            let thresholds = &thresholds;
            Box::pin(async move {
                let params = (now, offset, thresholds.as_str());
                tx.optional::<Supervise>(params).await?;
                tx.optional::<VisitsDue>((now, interval)).await?;
                Ok::<_, DbError>(())
            })
        })
        .await?;
        Ok(())
    }
}
