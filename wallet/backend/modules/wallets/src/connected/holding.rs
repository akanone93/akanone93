// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The hold of a movement and the payment outside that it covers (`WAL-025`, `WAL-029`).

use kit_db::{Context, RowId};
use kit_ids::MovementId;

use super::steps::{Outcome, Step};
use super::transfer::{ConnectedTransfer, Progress, Refs, run_row, total};
use super::{Connected, RemoteAnswer, RemoteChange};
use crate::Fault;
use crate::queries::{HoldAnswer, HoldMove, HoldRead};

impl Connected {
    /// Step 1: the hold, which counts only with its statement (`WAL-025`).
    pub(crate) async fn hold_step(
        &self,
        ctx: &mut Context,
        transfer: &ConnectedTransfer,
        refs: &Refs,
    ) -> Result<Option<Progress>, Fault> {
        let amount = total(transfer)?;
        let movement = transfer.movement;
        let change = RemoteChange::Hold {
            wallet_ref: refs.payer.clone(),
            amount,
            expires_at: transfer.expires_at,
            movement,
            hold_ref: None,
        };
        let step = Step {
            subject: run_row(movement),
            no: 1,
            operation: "hold",
            content: change.content(),
        };
        match self.drive(ctx, &step, &change, None).await? {
            Outcome::Unknown => return Ok(Some(Progress::InProgress)),
            Outcome::Refused | Outcome::Denied => {
                return self.fail(ctx, movement, "PROVIDER_REFUSED").await.map(Some);
            }
            Outcome::Done(None) => {}
            Outcome::Done(Some(answer)) => {
                self.store_hold(ctx, (step.subject, 1), &change, answer)
                    .await?;
            }
        }
        match self.hold(ctx, movement).await?.state.as_str() {
            "active" | "used" => Ok(None),
            _ => {
                self.alert(ctx, movement, "hold_not_proven").await?;
                self.release_and_fail(ctx, movement, "WLT-1060")
                    .await
                    .map(Some)
            }
        }
    }

    /// Step 2: money that goes on leaves only while the hold stands.
    pub(crate) async fn outside_step(
        &self,
        ctx: &mut Context,
        transfer: &ConnectedTransfer,
    ) -> Result<Option<Progress>, Fault> {
        if !transfer.outside {
            return Ok(None);
        }
        let movement = transfer.movement;
        let step = (run_row(movement), 5);
        let service = self.clone();
        let state = self
            .commit(ctx, "outside", move |tx| {
                let service = service.clone();
                Box::pin(async move {
                    let step = Step {
                        subject: step.0,
                        no: step.1,
                        operation: "outside",
                        content: String::new(),
                    };
                    Ok(service.record(tx, &step).await?.state)
                })
            })
            .await?;
        match state.as_str() {
            "done" => return Ok(None),
            "refused" => {
                return self
                    .release_and_fail(ctx, movement, "OUTSIDE_REFUSED")
                    .await
                    .map(Some);
            }
            "recorded" => {
                let hold = self.hold(ctx, movement).await?;
                if hold.told || hold.expires_at <= self.wallets.clock.now().unix_millis() {
                    return self
                        .release_and_fail(ctx, movement, "HOLD_ENDED")
                        .await
                        .map(Some);
                }
                self.mark_one(ctx, step, "sent").await?;
            }
            _ => {}
        }
        self.boundaries.step_boundary(kit_flow::Boundary::new(
            super::steps::FLOW,
            "outside",
            kit_flow::Moment::BeforeSending,
        ));
        let paid = self.owner.pay_outside(movement).await;
        match paid {
            Some(true) => self.mark_one(ctx, step, "done").await.map(|()| None),
            Some(false) => {
                self.mark_one(ctx, step, "refused").await?;
                self.release_and_fail(ctx, movement, "OUTSIDE_REFUSED")
                    .await
                    .map(Some)
            }
            None => {
                self.mark_one(ctx, step, "unknown").await?;
                Ok(Some(Progress::InProgress))
            }
        }
    }

    pub(crate) async fn release_and_fail(
        &self,
        ctx: &mut Context,
        movement: MovementId,
        code: &'static str,
    ) -> Result<Progress, Fault> {
        let hold = self.hold(ctx, movement).await?;
        if hold.state != "released" && !hold.reference.is_empty() {
            let change = RemoteChange::Release {
                hold_ref: hold.reference,
            };
            let step = Step {
                subject: run_row(movement),
                no: 2,
                operation: "release",
                content: change.content(),
            };
            match self.drive(ctx, &step, &change, None).await? {
                Outcome::Done(answer) => {
                    self.commit(ctx, "released", move |tx| {
                        let answer = answer.clone();
                        Box::pin(async move {
                            if let Some(answer) = answer {
                                Self::finish_step(tx, (run_row(movement), 2), &answer).await?;
                            }
                            tx.optional::<HoldMove>((run_row(movement), "released"))
                                .await?;
                            Ok(())
                        })
                    })
                    .await?;
                }
                // What stays held is never lost; it ends at the provider or is asked again.
                _ => return Ok(Progress::InProgress),
            }
        }
        self.fail(ctx, movement, code).await
    }

    pub(crate) async fn store_hold(
        &self,
        ctx: &mut Context,
        step: (RowId, i32),
        change: &RemoteChange,
        answer: RemoteAnswer,
    ) -> Result<bool, Fault> {
        let RemoteChange::Hold {
            wallet_ref,
            amount,
            expires_at,
            movement,
            ..
        } = change
        else {
            return Err(Fault::Damaged("change"));
        };
        let RemoteAnswer::Done {
            reference,
            statement,
            ..
        } = &answer
        else {
            return Err(Fault::Damaged("answer"));
        };
        let wanted = super::StatedHold {
            wallet_ref: wallet_ref.clone(),
            movement: *movement,
            amount: *amount,
            until: *expires_at,
        };
        let proven = statement
            .clone()
            .filter(|bytes| self.bank.statement(bytes) == Some(wanted));
        let ok = proven.is_some();
        let (run, ends, reference) = (
            run_row(*movement),
            expires_at.unix_millis(),
            reference.clone(),
        );
        self.commit(ctx, "hold answered", move |tx| {
            let (answer, reference, proven) = (answer.clone(), reference.clone(), proven.clone());
            Box::pin(async move {
                Self::finish_step(tx, step, &answer).await?;
                let params = (run, reference.as_str(), proven.as_deref(), ends);
                tx.optional::<HoldAnswer>(params).await?;
                Ok(())
            })
        })
        .await?;
        Ok(ok)
    }

    pub(crate) async fn hold(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<super::jobs::RemoteHold, Fault> {
        self.commit(ctx, "read hold", move |tx| {
            Box::pin(async move {
                let found = tx.optional::<HoldRead>((run_row(movement),)).await?;
                let (state, wallet, reference, expires_at, amount, currency, told) =
                    found.ok_or_else(Fault::not_found)?;
                Ok(super::jobs::RemoteHold {
                    state,
                    wallet,
                    reference: reference.unwrap_or_default(),
                    expires_at,
                    amount,
                    currency,
                    told,
                })
            })
        })
        .await
    }
}
