// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Disputes that the system opens or follows (SUP-071 to 075). The program calls these when an
//! event arrives; each may be told again and changes nothing the second time.

use kit_contract::{Code, Refusal, Token};
use kit_db::{At, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::MovementId;

use crate::dispute::{Opening, rule_of};
use crate::dispute_row::DisputeRow;
use crate::dispute_sweep::work;
use crate::fault::Fault;
use crate::queries::{CardChanged, MarkOverdueDispute, Overdue, QueueDispute, TokenDelivered};
use crate::{Ports, SupportError, SupportModule, SweepFailed};

impl<P: Ports> SupportModule<P> {
    /// A movement failed or settlement opened an exception (`movement.failed`): where money
    /// left the customer without a completed payment, a `failed_but_charged` dispute is opened
    /// with a reversal prepared for staff, and the customer is told (SUP-071).
    ///
    /// # Errors
    /// While `movement` or the settings do not answer; the event is then told again.
    pub async fn money_taken(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<(), Refusal<SupportError>> {
        let kind = "failed_but_charged";
        Ok(self
            .open_by_event(ctx, movement, kind, "system", None)
            .await?)
    }

    /// `payment.tokenMissing`: one `not_delivered` dispute, through which the biller is asked
    /// (SUP-072).
    ///
    /// # Errors
    /// As [`money_taken`](Self::money_taken).
    pub async fn token_missing(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<(), Refusal<SupportError>> {
        let kind = "not_delivered";
        Ok(self
            .open_by_event(ctx, movement, kind, "system", None)
            .await?)
    }

    /// `payment.tokenReady`: what was missing has come, and no money goes back (SUP-072).
    ///
    /// # Errors
    /// Of the database.
    pub async fn token_ready(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<(), SweepFailed> {
        let row = RowId::new(movement.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "support.system",
            "token_ready 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(work(), |tx| {
            Box::pin(async move {
                tx.run::<TokenDelivered>((row,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(())
    }

    /// `card.disputeRaised`: one dispute for it, of the kind that `cards` names (SUP-074).
    ///
    /// # Errors
    /// As [`money_taken`](Self::money_taken).
    pub async fn card_dispute_raised(
        &self,
        ctx: &mut Context,
        reference: &Token,
        movement: MovementId,
        kind: &Code,
    ) -> Result<(), Refusal<SupportError>> {
        let card = Some(reference.as_str());
        Ok(self
            .open_by_event(ctx, movement, kind.as_str(), "card", card)
            .await?)
    }

    /// `card.disputeChanged`: noted and shown to staff. It sets no result (SUP-074).
    ///
    /// # Errors
    /// Of the database.
    pub async fn card_dispute_changed(
        &self,
        ctx: &mut Context,
        reference: &Token,
        state: &Code,
    ) -> Result<(), SweepFailed> {
        self.boundaries.step_boundary(Boundary::new(
            "support.system",
            "card_dispute_changed 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(work(), |tx| {
            Box::pin(async move {
                tx.run::<CardChanged>((reference.as_str(), state.as_str()))
                    .await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(())
    }

    async fn open_by_event(
        &self,
        ctx: &mut Context,
        movement: MovementId,
        kind: &str,
        source: &'static str,
        card: Option<&str>,
    ) -> Result<(), Fault> {
        let found = self.ports.event_movement(movement).await;
        let Some(found) = found.ok_or_else(Fault::unanswered)? else {
            return Ok(());
        };
        // A card dispute is followed also where the money is not missing, and so is a purchase
        // that was paid and brought no token.
        if source == "system" && !found.unpaid && kind != "not_delivered" {
            return Ok(());
        }
        let settings = self.settings().await?;
        let rule = rule_of(&settings.disputes, kind)?;
        let owner = found.party.to_string();
        let by = if source == "card" { "cards" } else { "system" };
        self.boundaries.step_boundary(Boundary::new(
            "support.system",
            "open_by_event 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(work(), |tx| {
            let opening = Opening {
                owner: &owner,
                party: found.party,
                by,
                source,
                movement_id: movement,
                movement: &found.movement,
                rule,
                answers: &[],
                note: None,
                card,
            };
            let settings = &settings;
            Box::pin(async move {
                if let Some(id) = self.enter_dispute(tx, settings, &opening).await? {
                    let row = RowId::new(id.to_bytes());
                    tx.run::<QueueDispute>((row, "tell", "number_and_date", "normal"))
                        .await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// SUP-075: a dispute past its longest time is raised to the head of disputes, and the
    /// customer told a new date. Time closes nothing.
    pub(crate) async fn raise_overdue(&self, ctx: &mut Context) -> Result<(), Fault> {
        let rows = ctx
            .read_boxed(|rx| Box::pin(async move { Ok::<_, Fault>(rx.all::<Overdue>(()).await?) }))
            .await?;
        if rows.is_empty() {
            return Ok(());
        }
        let settings = self.settings().await?;
        let calendar = settings.calendar.as_ref().ok_or_else(Fault::unanswered)?;
        for (document,) in rows {
            let row = DisputeRow::read(&document)?;
            let from = row.moment("due_ms")?.max(self.clock.now());
            let days = u32::try_from(row.number_at("longest_days")?)
                .map_err(|_| Fault::Damaged("days"))?;
            let business = row.flag("business_days") == Some(true);
            let new =
                crate::dates::due(calendar, from, days, business).ok_or_else(Fault::unanswered)?;
            let id = row.row()?;
            self.boundaries.step_boundary(Boundary::new(
                "support.system",
                "raise_overdue 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(work(), |tx| {
                Box::pin(async move {
                    if tx.run::<MarkOverdueDispute>((id, At(new))).await? == 1 {
                        tx.run::<QueueDispute>((id, "queue", "dispute_overdue", "critical"))
                            .await?;
                        tx.run::<QueueDispute>((id, "tell", "new_date", "high"))
                            .await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}
