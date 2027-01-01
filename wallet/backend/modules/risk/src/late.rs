// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A screening result that arrives late, and the restriction of a match.

use kit_contract::Admitted;
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};

use crate::fault::Fault;
use crate::once::{Once, row, uuid};
use crate::queries::{
    AddDue, AdvanceRescreen, CaseOf, CloseScreeningCase, DecideSystem, DueDone, DueParties,
    FindScreening, HeldOnlyScreening, LateRescreen, LockCaseOf, MovementOpen, OpenRescreen,
    Restricted, ScreeningMoved, ScreeningSeen, SetScreening, Unrestricted,
};
use crate::{
    ReceiveScreeningResultRequest, ReceiveScreeningResultResponse, RiskCaseResult, RiskEvent,
    RiskModule, RiskMovementCause, RiskMovementReleased, Settings, op,
};

use crate::screen::{Material, ScreenAnswer};

impl RiskModule {
    /// `risk.ReceiveScreeningResult`: a late answer. A clear one releases a payment that
    /// only the screening held (`RSK-063`).
    pub(crate) async fn late_result(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReceiveScreeningResult>,
        request: ReceiveScreeningResultRequest,
    ) -> Result<ReceiveScreeningResultResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let id = row(request.screening_id.as_str()).ok_or(Fault::invalid("screening_id"))?;
        let seen = tx.optional::<ScreeningSeen>((id,)).await?;
        let seen = seen.ok_or(Fault::General(GeneralError::NotFound))?;
        if seen.2 == "unclear" || seen.2 == "requested" {
            // The person and the entries are read before any row is locked.
            let answer = ScreenAnswer {
                list_versions: request
                    .list_versions
                    .iter()
                    .map(|v| v.as_str().to_owned())
                    .collect(),
                hits: request.hits.clone(),
            };
            let material = self.material(&seen.0, Some(answer)).await;
            self.late(tx, id, &seen, &material).await?;
        }
        let response = ReceiveScreeningResultResponse {};
        once.keep(tx, &response).await?;
        Ok(response)
    }

    /// Takes a late answer in, if nothing changed since the person was read.
    async fn late(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        seen: &(String, Option<String>, String),
        material: &Material,
    ) -> Result<(), Fault> {
        // The case first, as a decision on it does.
        tx.lock::<LockCaseOf>(&[id]).await?;
        let found = tx.lock::<FindScreening>(&[id]).await?.into_iter().next();
        let moved = tx.optional::<ScreeningMoved>((id, &seen.0)).await?;
        if found.as_ref() != Some(seen) || moved.is_none_or(|r| r.0) {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        let (subject, movement, _) = seen;
        let judged = self.judged(tx, subject, material).await?;
        let next = if judged.clear { "clear" } else { "unclear" };
        tx.run::<SetScreening>((id, next, &judged.versions, &judged.hits))
            .await?;
        if judged.clear {
            tx.run::<CloseScreeningCase>((&uuid(id),)).await?;
            if let Some(movement) = movement {
                let settings = self.ports.settings();
                release(tx, &settings, movement, &uuid(id)).await?;
            }
        }
        Ok(())
    }

    /// Queues a party for screening, for example after a change of its name.
    pub(crate) async fn queue_screening(
        tx: &mut Tx<'_>,
        party: &str,
        cause: &str,
    ) -> Result<(), Fault> {
        tx.run::<AddDue>((party, cause)).await?;
        Ok(())
    }

    /// The screenings that are due: single parties, and the next page of a run over all
    /// parties. The position moves only when its page is screened (`RSK-064`).
    pub(crate) async fn screen_due(&self, ctx: &mut Context) -> Result<(), Fault> {
        let most = i64::from(self.ports.settings().upkeep_batch);
        let given = i64::from(self.ports.settings().rescreen_seconds);
        let (due, run, late) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let due = rx.all::<DueParties>((most,)).await?;
                    let run = rx.optional::<OpenRescreen>(()).await?;
                    let late = rx.optional::<LateRescreen>((given,)).await?;
                    Ok::<_, Fault>((due, run, late))
                })
            })
            .await?;
        if late == Some((true,)) {
            self.ports.rescreen_late();
        }
        for (party, cause) in due {
            self.one(ctx, &party, &cause).await?;
            let party = &*party;
            self.boundaries.step_boundary(Boundary::new(
                "risk.late",
                "screen_due 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("risk.Screen"), |tx| {
                Box::pin(async move {
                    tx.run::<DueDone>((party,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        if let Some((list, version, position)) = run {
            let Some(parties) = self.ports.parties_after(&position, most).await else {
                return Ok(());
            };
            for party in &parties {
                self.one(ctx, party, "list_update").await?;
            }
            let done = parties.is_empty();
            let next = parties.last().cloned().unwrap_or(position);
            let (list, version, next) = (&*list, &*version, &*next);
            self.boundaries.step_boundary(Boundary::new(
                "risk.late",
                "screen_due 2",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("risk.Screen"), |tx| {
                Box::pin(async move {
                    tx.run::<AdvanceRescreen>((list, version, next, done))
                        .await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        self.restrict(ctx).await
    }

    /// `RSK-066`: the restriction of a matched party is repeated until it is done.
    async fn restrict(&self, ctx: &mut Context) -> Result<(), Fault> {
        let most = i64::from(self.ports.settings().upkeep_batch);
        let open = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<Unrestricted>((most,)).await }))
            .await?;
        for (party,) in open {
            if !self.ports.restrict_party(&party).await {
                continue;
            }
            let party = &*party;
            self.boundaries.step_boundary(Boundary::new(
                "risk.late",
                "restrict 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("risk.RestrictParty"), |tx| {
                Box::pin(async move {
                    tx.run::<Restricted>((party,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}

/// Releases a movement where only its screening held it, and ends its case.
async fn release(
    tx: &mut Tx<'_>,
    settings: &Settings,
    movement: &str,
    screening: &str,
) -> Result<(), Fault> {
    let open = tx.optional::<MovementOpen>((movement,)).await?;
    let only = tx.optional::<HeldOnlyScreening>((movement,)).await?;
    if open.is_none_or(|r| r.0) || !only.is_some_and(|r| r.0) {
        return Ok(());
    }
    // A case that staff or time have decided stays as they decided it.
    let found = tx.optional::<CaseOf>((movement, "held_movement")).await?;
    let id = match found {
        Some((id, _)) => crate::cases::case_id(id)?,
        None => crate::cases::held(tx, settings, movement, screening).await?,
    };
    // The row was locked before the screening; a decided case is not touched.
    let row = RowId::new(id.to_bytes());
    let decided = tx
        .run::<DecideSystem>((row, "release", "late_screening"))
        .await?;
    if decided == 0 {
        return Ok(());
    }
    let result = Some(RiskCaseResult::Release);
    crate::cases::closed(tx, row, "held_movement", movement, result).await?;
    let event = RiskEvent::MovementReleased(RiskMovementReleased {
        movement_id: kit_ids::MovementId::parse(movement).map_err(|_| Fault::Damaged)?,
        case_id: id,
        cause: RiskMovementCause::LateScreening,
    });
    kit_events::write(tx, movement, &event).await?;
    Ok(())
}
