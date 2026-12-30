// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the hand-over stores and reads beside the delivery itself.

use std::sync::Arc;

use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use kit_money::Money;
use tokio::sync::Mutex;

use crate::fault::Fault;
use crate::gate::standing;
use crate::ports::{Provider, Reach};
use crate::queries::{CampaignHealth, DomainOk, Live, PushFailed, PutFact, Spend};
use crate::{MessageError, MessageModule};

/// Between two checks of the sender domains, in milliseconds.
const DAY: i64 = 86_400_000;

/// Where the campaign of a delivery stands.
pub(crate) enum Campaign {
    Running,
    Paused,
    Stopped,
}

impl MessageModule {
    /// The check of the sender domains, at the start and then once a day (`MSG-025`).
    pub(crate) async fn daily(
        &self,
        ctx: &mut Context,
        checked: &Mutex<Option<i64>>,
    ) -> Result<(), kit_contract::Refusal<MessageError>> {
        let now = self.clock.now().unix_millis();
        {
            let mut last = checked.lock().await;
            if last.is_some_and(|at| now.saturating_sub(at) < DAY) {
                return Ok(());
            }
            *last = Some(now);
        }
        self.check_domains(ctx).await
    }

    pub(crate) async fn domain_ok(
        &self,
        ctx: &mut Context,
        provider: &Arc<dyn Provider>,
    ) -> Result<bool, Fault> {
        let name = provider.name().to_owned();
        let found = ctx
            .read_boxed(|tx| {
                let name = &name;
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<DomainOk>((name,)).await?) })
            })
            .await?;
        Ok(found == Some((true,)))
    }

    /// Whether what is claimed may still leave. A message of no campaign may.
    pub(crate) async fn live(&self, ctx: &mut Context, id: RowId) -> Result<Campaign, Fault> {
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Live>((id,)).await?) })
            })
            .await?;
        Ok(match found.as_ref().map(|(state,)| state.as_str()) {
            None | Some("trial" | "running") => Campaign::Running,
            Some("stopped") => Campaign::Stopped,
            Some(_) => Campaign::Paused,
        })
    }

    pub(crate) async fn remember(
        &self,
        ctx: &mut Context,
        party: PartyId,
        reach: &Reach,
    ) -> Result<(), Fault> {
        let id = RowId::new(party.to_bytes());
        let (standing, sms, email) = (standing(reach.standing), reach.sms, reach.email);
        let boundary = Boundary::new("message.Remember", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("message.Send"), |tx| {
            Box::pin(async move {
                tx.run::<PutFact>((id, standing, sms, email)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn push_failed(&self, ctx: &mut Context, device: RowId) -> Result<(), Fault> {
        let limit = i32::try_from(self.book.timing().push_failures).unwrap_or(1);
        let boundary = Boundary::new("message.PushFailed", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("message.Send"), |tx| {
            Box::pin(async move {
                tx.optional::<PushFailed>((device, limit)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Counts the cost of an SMS and tells staff at 80 and 100 percent of the budget.
    pub(crate) async fn count_cost(&self, tx: &mut Tx<'_>, parts: u32) -> Result<(), Fault> {
        let timing = self.book.timing();
        let Some(price) = timing.sms_part_cost.filter(|_| parts > 0) else {
            return Ok(());
        };
        let cost = price.minor_units().saturating_mul(i64::from(parts));
        let budget = timing.sms_budget.map(Money::minor_units);
        let level = tx.optional::<Spend>((cost, budget)).await?;
        if let Some((level @ (80 | 100),)) = level {
            let what = format!("{}:{level}", self.clock.now().unix_millis());
            crate::intake::alert(tx, "budget", &what, "sms_budget").await?;
        }
        Ok(())
    }

    /// Pauses a campaign of which too many fail, and tells staff.
    pub(crate) async fn watch_campaign(&self, tx: &mut Tx<'_>, id: RowId) -> Result<(), Fault> {
        let share = i32::try_from(self.book.timing().bulk_fail_percent).unwrap_or(0);
        if tx.optional::<CampaignHealth>((id, share)).await? == Some((true,)) {
            let what = crate::content::hex(id.as_bytes());
            crate::intake::alert(tx, "campaign", &what, "bulk_failures").await?;
        }
        Ok(())
    }
}
