// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How the end of an order reaches the owner of its content (BUS-020, BUS-024, BUS-029), and
//! the work of the worker on orders. An answer that does not come leaves the order as it was.

use kit_contract::KeptApproval;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, PartyId};
use serde_json::{Value, json};

use crate::module::{said, tell};
use crate::orders::{parsed, tell_order};
use crate::queries::{
    ExpireOrders, FinishOrder, Handed, OpenOrders, OrderEnd, Released, RemindOrders, StartRelease,
};
use crate::{BusinessEvent, BusinessModule, BusinessOrderDecided, Fault, Taken, Unavailable};

/// One end of an order that its content has not yet heard of.
struct Ended {
    state: String,
    kind: String,
    content_id: String,
    organisation: PartyId,
}

fn hex32(text: &str) -> Result<[u8; 32], Fault> {
    let damaged = Fault::Damaged("hash");
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return Err(damaged);
    }
    let mut out = [0_u8; 32];
    for (to, pair) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
        let pair = core::str::from_utf8(pair).map_err(|_| Fault::Damaged("hash"))?;
        *to = u8::from_str_radix(pair, 16).map_err(|_| Fault::Damaged("hash"))?;
    }
    Ok(out)
}

/// The evidence as the votes hold it.
pub(crate) fn kept(all: &Value) -> Result<Vec<KeptApproval>, Fault> {
    let damaged = || Fault::Damaged("approval");
    let list = all.as_array().ok_or_else(damaged)?;
    list.iter()
        .map(|one| {
            Ok(KeptApproval {
                party: PartyId::parse(said(one, "party")).map_err(|_| damaged())?,
                approval: ApprovalId::parse(said(one, "approval")).map_err(|_| damaged())?,
                content: hex32(said(one, "content"))?,
            })
        })
        .collect()
}

impl BusinessModule {
    /// Today, as the date in UTC.
    pub(crate) fn today(&self) -> String {
        let now = self.clock.now().to_string();
        now.get(..10).unwrap_or_default().to_owned()
    }

    async fn ended(&self, ctx: &mut Context, order: &str) -> Result<Option<Ended>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.orders",
            "read_end",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::operation("business.order"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<OrderEnd>((order,)).await?) })
            })
            .await?;
        let Some(text) = row.and_then(|row| row.0) else {
            return Ok(None);
        };
        let value = parsed(&text)?;
        if value.get("handed").and_then(Value::as_bool) != Some(false) {
            return Ok(None);
        }
        Ok(Some(Ended {
            state: said(&value, "state").to_owned(),
            kind: said(&value, "kind").to_owned(),
            content_id: said(&value, "content_id").to_owned(),
            organisation: PartyId::parse(said(&value, "organisation"))
                .map_err(|_| Fault::Damaged("organisation"))?,
        }))
    }

    /// Hands an order that was approved, declined, expired or withdrawn to the owner of its
    /// content; nothing where there is nothing to hand over yet.
    pub(crate) async fn hand_over(&self, ctx: &mut Context, order: &str) -> Result<(), Fault> {
        let Some(end) = self.ended(ctx, order).await? else {
            return Ok(());
        };
        match end.state.as_str() {
            "approved" => self.release(ctx, order, &end).await,
            "declined" | "expired" | "withdrawn" => self.cancel(ctx, order, &end).await,
            _ => Ok(()),
        }
    }

    async fn release(&self, ctx: &mut Context, order: &str, end: &Ended) -> Result<(), Fault> {
        let flow = "business.DecideApproval";
        self.boundaries
            .step_boundary(Boundary::new(flow, "decide_movement", Moment::BeforeChange));
        let today = self.today();
        let row = ctx
            .transaction_boxed(Cause::operation(flow), |tx| {
                let today = &today;
                Box::pin(async move {
                    Ok::<_, Fault>(tx.optional::<StartRelease>((order, today)).await?)
                })
            })
            .await?;
        let Some(text) = row.and_then(|row| row.0) else {
            return Ok(());
        };
        let approvals = parsed(&text)?;
        let approvals = kept(approvals.get("approvals").unwrap_or(&Value::Null))?;
        self.boundaries.step_boundary(Boundary::new(
            flow,
            "decide_movement",
            Moment::BeforeSending,
        ));
        let taken = if end.kind == "file" {
            self.file_approved(ctx, &end.content_id, &approvals).await?
        } else {
            self.others
                .release(end.organisation, &end.content_id, &approvals)
                .await?
        };
        self.record_release(ctx, order, taken == Taken::Accepted)
            .await
    }

    /// The container of an approved file is submitted by the part that owns files; until it
    /// does, the order stays approved.
    async fn file_approved(
        &self,
        _: &mut Context,
        _: &str,
        _: &[KeptApproval],
    ) -> Result<Taken, Fault> {
        core::future::ready(Err(Unavailable.into())).await
    }

    async fn record_release(
        &self,
        ctx: &mut Context,
        order: &str,
        accepted: bool,
    ) -> Result<(), Fault> {
        let flow = "business.DecideApproval";
        self.boundaries
            .step_boundary(Boundary::new(flow, "decide_movement", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(flow), |tx| {
            Box::pin(async move {
                let row = tx.optional::<Released>((order, accepted)).await?;
                // A refusal of the whole order is told; an order taken on is already decided.
                if row.is_some_and(|row| row.0) && !accepted {
                    let end = tx.optional::<OrderEnd>((order,)).await?;
                    let end = parsed(&end.and_then(|row| row.0).unwrap_or_default())?;
                    let event = BusinessOrderDecided {
                        order_id: crate::module::accept(json!(order))?,
                        outcome: crate::BusinessOrderState::Declined,
                    };
                    let account = said(&end, "account");
                    tell(tx, account, BusinessEvent::OrderDecided(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn cancel(&self, ctx: &mut Context, order: &str, end: &Ended) -> Result<(), Fault> {
        let flow = "business.WithdrawOrder";
        self.boundaries.step_boundary(Boundary::new(
            flow,
            "cancel_movement",
            Moment::BeforeSending,
        ));
        // A file that was not submitted has nothing outside the module to cancel.
        if end.kind != "file" {
            self.others
                .cancel(end.organisation, &end.content_id)
                .await?;
        }
        self.boundaries
            .step_boundary(Boundary::new(flow, "cancel_movement", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(flow), |tx| {
            Box::pin(async move {
                tx.optional::<Handed>((order,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The work of the worker on orders: expires those whose time has passed (BUS-024),
    /// reminds (BUS-027) and hands over every end that its owner has not heard of (BUS-029).
    ///
    /// # Errors
    /// The database; an owner that does not answer is asked again at the next run.
    pub async fn run_orders(&self, ctx: &mut Context) -> Result<(), Fault> {
        let after = crate::account::seconds(self.settings.reminder_after)?;
        let urgent = crate::account::seconds(self.settings.urgent_reminder_after)?;
        self.boundaries.step_boundary(Boundary::new(
            "business.orders",
            "expire",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.orders"), |tx| {
            Box::pin(async move {
                let row = tx.optional::<ExpireOrders>((100,)).await?;
                let gone = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
                for one in gone.as_array().into_iter().flatten() {
                    let mut one = one.clone();
                    if let Some(object) = one.as_object_mut() {
                        object.insert("state".to_owned(), json!("expired"));
                    }
                    tell_order(tx, &one).await?;
                }
                let row = tx.optional::<RemindOrders>((after, urgent, 100)).await?;
                let due = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
                for one in due.as_array().into_iter().flatten() {
                    tell_order(tx, one).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.hand_over_open(ctx).await
    }

    async fn hand_over_open(&self, ctx: &mut Context) -> Result<(), Fault> {
        let today = self.today();
        let rows = ctx
            .read_boxed(|rx| {
                let today = &today;
                Box::pin(async move { rx.all::<OpenOrders>((today,)).await })
            })
            .await?;
        for (order,) in rows {
            match self.hand_over(ctx, &order).await {
                // Nobody answers for this one: it stays and the others go on.
                Ok(()) | Err(Fault::General(_) | Fault::Passed(_)) => {}
                Err(fault) => return Err(fault),
            }
        }
        Ok(())
    }

    /// `movement` reports the end of what an order was for: the order is done.
    ///
    /// # Errors
    /// The database, or a result that is none of `completed`, `failed` and `partly`.
    pub async fn order_finished(
        &self,
        ctx: &mut Context,
        content_id: &str,
        result: &str,
    ) -> Result<(), Fault> {
        if !matches!(result, "completed" | "failed" | "partly") {
            return Err(Fault::invalid("result"));
        }
        self.boundaries.step_boundary(Boundary::new(
            "business.orders",
            "finish",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.orders"), |tx| {
            Box::pin(async move {
                tx.optional::<FinishOrder>((content_id, result)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
