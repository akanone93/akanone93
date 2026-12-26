// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a later run does outside. An errand is marked only after it was done, and what is
//! asked again changes nothing there.

use kit_db::{At, Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::core::read_id;
use crate::fault::Fault;
use crate::queries::{CloseOverdue, DueErrands, ErrandDone, ServiceFacts};
use crate::{AgentModule, Notice, Outside, Values};

impl<O: Outside> AgentModule<O> {
    /// Ends overdue shifts and runs the errands that are due.
    pub(crate) async fn errands(
        &self,
        ctx: &mut Context,
        values: &Values,
        page: i64,
    ) -> Result<(), Fault> {
        let now = self.clock.now();
        let before = now
            .unix_millis()
            .saturating_sub(values.shift_max_seconds.saturating_mul(1000));
        let before =
            kit_ids::Instant::from_unix_millis(before).map_err(|_| crate::fault::DAMAGED)?;
        self.boundaries
            .step_boundary(Boundary::new("agent.Tend", "shifts", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
            Box::pin(async move {
                tx.optional::<CloseOverdue>((At(before), At(now), page))
                    .await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let due = ctx
            .read_boxed(|tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.all::<DueErrands>((At(now), page)).await?) },
                )
            })
            .await?;
        let mut failed = None;
        for (id, kind, subject, party) in due {
            // One errand without an answer does not hold back the others.
            if let Err(fault) = self.errand(ctx, &kind, &subject, &party).await {
                failed = Some(fault);
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "agent.Tend",
                "errand_done",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
                Box::pin(async move {
                    tx.run::<ErrandDone>((id, At(now))).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        failed.map_or(Ok(()), Err)
    }

    async fn errand(
        &self,
        ctx: &mut Context,
        kind: &str,
        subject: &str,
        party: &str,
    ) -> Result<(), Fault> {
        let notice = match kind {
            "difference" => Notice::CashDifference {
                shift: subject.to_owned(),
            },
            "not_counted" => Notice::ShiftNotCounted {
                shift: subject.to_owned(),
            },
            "cash_in" => self.deposited(ctx, subject).await?,
            _ => return Err(crate::fault::DAMAGED),
        };
        self.tell_party(read_id(party)?, notice).await
    }

    async fn deposited(&self, ctx: &mut Context, quote: &str) -> Result<Notice, Fault> {
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<ServiceFacts>((quote,)).await?) },
                )
            })
            .await?;
        let (amount_minor, fee_minor, currency, outlet_number, outlet_name, reference) =
            found.ok_or(crate::fault::DAMAGED)?;
        Ok(Notice::CashDeposited {
            amount_minor,
            fee_minor,
            currency,
            outlet_number,
            outlet_name,
            reference,
        })
    }

    pub(crate) async fn tell_party(&self, party: PartyId, notice: Notice) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new("agent.Tend", "notify", Moment::BeforeSending));
        Ok(self.outside.notify(party, notice).await?)
    }
}
