// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An amount kept at a receiver for a short time (`RSK-098`, `RSK-099`). It is never taken.
//! The row is written before the part that restricts is asked, so that what a stopped call
//! left behind is freed again at its end.

use kit_contract::{Admitted, UuidText};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{CaseId, Instant};
use kit_money::Money;

use crate::cases::{self, Derived, conflict, staff};
use crate::fault::Fault;
use crate::once::{row, uuid};
use crate::queries::{
    AddKept, FreeDueNow, Keepable, KeptByMovement, KeptByRestriction, LockSubjects, Prolong,
    SetFree, SetKept, ToFree,
};
use crate::{
    KeepAmountRequest, KeepAmountResponse, ReleaseAmountRequest, ReleaseAmountResponse, RiskError,
    RiskKeepChange, RiskModule, op,
};

const REFUSED: Fault = Fault::Own(RiskError::AmountNotKept);

/// The longest that `trust.keepTime` may be.
const MOST_SECONDS: u32 = 72 * 3_600;

struct Wanted {
    movement: String,
    report: String,
    wallet: String,
    reporter: String,
    receiver: String,
    currency: String,
    amount: i64,
}

/// What the module has of the amount once it is written; the same again on a repeat.
async fn record(
    tx: &mut Tx<'_>,
    wanted: &Wanted,
    id: RowId,
    (window, time, per_reporter): (i32, i32, i64),
) -> Result<(i64, At, bool), Fault> {
    let key = [format!("keep:{}", wanted.reporter)];
    tx.optional::<LockSubjects>((&key,)).await?;
    let first = tx.optional::<KeptByMovement>((&*wanted.movement,)).await?;
    if let Some((_, report, wallet, amount, ends, state)) = first {
        let same = report == wanted.report && wallet == wanted.wallet && state != "free";
        return same
            .then_some((amount, ends, state == "kept"))
            .ok_or(REFUSED);
    }
    let params = (
        &*wanted.movement,
        &*wanted.reporter,
        &*wanted.receiver,
        window,
        &*wanted.currency,
        per_reporter,
        &*wanted.report,
    );
    let paid = tx.optional::<Keepable>(params).await?;
    if paid.is_none_or(|p| wanted.amount > p.0) {
        return Err(REFUSED);
    }
    let params = (
        &*wanted.movement,
        id,
        &*wanted.report,
        &*wanted.reporter,
        &*wanted.wallet,
        wanted.amount,
        &*wanted.currency,
        time,
    );
    let (ends,) = tx
        .optional::<AddKept>(params)
        .await?
        .ok_or(Fault::Damaged)?;
    Ok((wanted.amount, ends, false))
}

fn away() -> Fault {
    let after = core::time::Duration::from_secs(1);
    Fault::General(GeneralError::DependencyUnavailable { after })
}

fn kept(
    id: RowId,
    currency: kit_money::Currency,
    amount: i64,
    ends: Instant,
) -> Result<KeepAmountResponse, Fault> {
    Ok(KeepAmountResponse {
        restriction_id: UuidText::parse(&uuid(id)).map_err(|_| Fault::Damaged)?,
        amount: Money::new(currency, amount),
        ends_at: ends,
    })
}

impl RiskModule {
    /// `risk.KeepAmount`, for `trust`: every condition must hold, and an unknown answer is
    /// not one.
    pub(crate) async fn keep(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::KeepAmount>,
        request: KeepAmountRequest,
    ) -> Result<KeepAmountResponse, Fault> {
        let module = admitted.principal().calling_module();
        if module.map(kit_contract::Module::name) != Some("trust") {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let settings = self.ports.settings();
        let currency = request.amount.currency();
        let amount = request.amount.minor_units();
        let confirmation = request.confirmation.as_ref().ok_or(REFUSED)?;
        if !settings.keeping.on || currency.code() != settings.currency || amount <= 0 {
            return Err(REFUSED);
        }
        let movement = request.movement_id.to_string();
        let report = request.report_id.to_string();
        let wallet = request.wallet_id.to_string();
        let reporter = self.ports.reported(&report, &movement, confirmation).await;
        let receiver = self.ports.receiver_of(&wallet).await;
        let (Some(reporter), Some(receiver)) = (reporter, receiver) else {
            return Err(REFUSED);
        };
        if reporter == receiver {
            return Err(REFUSED);
        }
        let id = CaseId::derived("kept", &movement)?;
        let id = RowId::new(id.to_bytes());
        let number = |n: u32| i32::try_from(n).unwrap_or(0);
        let limits = (
            number(settings.keeping.window),
            number(settings.keeping.time.min(MOST_SECONDS)),
            i64::from(settings.keeping.per_reporter),
        );
        let wanted = Wanted {
            movement,
            report,
            wallet,
            reporter,
            receiver,
            currency: currency.code().to_owned(),
            amount,
        };
        let wanted = &wanted;
        let (asked, ends, done) = ctx
            .transaction_boxed(Cause::operation("risk.KeepAmount"), |tx| {
                Box::pin(record(tx, wanted, id, limits))
            })
            .await?;
        if done {
            return kept(id, currency, asked, ends.0);
        }
        let restriction = uuid(id);
        let found = self
            .ports
            .restrict_amount(&restriction, &wanted.wallet, asked, ends.0)
            .await;
        let found = found.ok_or_else(away)?;
        if found <= 0 || found > asked {
            self.free(ctx, id).await?;
            return Err(REFUSED);
        }
        let set = ctx
            .transaction_boxed(Cause::operation("risk.AmountKept"), |tx| {
                Box::pin(async move { tx.run::<SetKept>((id, found)).await.map_err(Fault::from) })
            })
            .await?;
        if set == 0 {
            self.free(ctx, id).await?;
            return Err(REFUSED);
        }
        kept(id, currency, found, ends.0)
    }

    /// Frees one amount: noted as due first, so that the job repeats what fails here.
    async fn free(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        ctx.transaction_boxed(Cause::operation("risk.FreeDue"), |tx| {
            Box::pin(async move {
                tx.run::<FreeDueNow>((id, None)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        if !self.ports.free_amount(&uuid(id)).await {
            return Err(away());
        }
        ctx.transaction_boxed(Cause::operation("risk.AmountFreed"), |tx| {
            Box::pin(async move {
                tx.run::<SetFree>((id,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// `risk.ReleaseAmount`: `trust` frees; two persons free or prolong with a case.
    pub(crate) async fn release_kept(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReleaseAmount>,
        request: ReleaseAmountRequest,
    ) -> Result<ReleaseAmountResponse, Fault> {
        let module = admitted.principal().calling_module();
        let trust = module.map(kit_contract::Module::name) == Some("trust");
        let id = row(request.restriction_id.as_str()).ok_or(Fault::invalid("restriction_id"))?;
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.optional::<KeptByRestriction>((id,))
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        let (reporter, wallet, report, amount, ends, state, over, receiver) =
            found.ok_or(Fault::General(GeneralError::NotFound))?;
        let answer = |free, ends_at| ReleaseAmountResponse {
            restriction_id: request.restriction_id.clone(),
            free,
            ends_at,
        };
        let signers = if trust {
            if request.change != RiskKeepChange::Free {
                return Err(Fault::General(GeneralError::NotAllowed));
            }
            None
        } else {
            let (first, second) = staff(admitted)?;
            let second = second.filter(|s| *s != first);
            let second = second.ok_or(Fault::Own(RiskError::ConflictOfInterest))?;
            let case = request.case_id.ok_or(Fault::invalid("case_id"))?;
            Some((first, second, RowId::new(case.to_bytes())))
        };
        if let Some((first, second, case)) = &signers {
            let persons = [first.clone(), second.clone()];
            let persons = &persons;
            let parties = [reporter, receiver];
            let parties = &parties;
            let (case, report) = (*case, &*report);
            ctx.transaction_boxed(Cause::operation("risk.CheckSigners"), |tx| {
                Box::pin(async move {
                    let found = cases::lock_row(tx, case).await?;
                    // Only the case of this report.
                    found
                        .filter(|c| c.kind == "customer_report" && c.subject == report)
                        .ok_or(Fault::invalid("case_id"))?;
                    let (own, related) = conflict(tx, persons, parties).await?;
                    if own || related {
                        return Err(Fault::Own(RiskError::ConflictOfInterest));
                    }
                    Ok(())
                })
            })
            .await?;
        }
        if request.change == RiskKeepChange::Free {
            if state != "free" {
                self.free(ctx, id).await?;
            }
            return Ok(answer(true, None));
        }
        let (first, second, case) = signers.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let until = request.ends_at.ok_or(Fault::invalid("ends_at"))?;
        if state != "kept" || over {
            return Err(REFUSED);
        }
        if until != ends.0 {
            let now = self.clock.now().unix_millis();
            let latest = now.saturating_add(i64::from(MOST_SECONDS).saturating_mul(1_000));
            if until <= ends.0 || until.unix_millis() > latest {
                return Err(Fault::invalid("ends_at"));
            }
            let (first, second) = (&first, &second);
            let done = ctx
                .transaction_boxed(Cause::operation("risk.ProlongAmount"), |tx| {
                    Box::pin(async move {
                        let params = (id, At(until), case, &**first, &**second);
                        tx.run::<Prolong>(params).await.map_err(Fault::from)
                    })
                })
                .await?;
            if done == 0 {
                return Err(REFUSED);
            }
        }
        let found = self
            .ports
            .restrict_amount(&uuid(id), &wallet, amount, until)
            .await;
        found.ok_or_else(away)?;
        Ok(answer(false, Some(until)))
    }

    /// What reached its end, or whose report ended without "confirmed", is freed.
    pub(crate) async fn free_due(&self, ctx: &mut Context) -> Result<(), Fault> {
        let most = i64::from(self.ports.settings().upkeep_batch);
        let due = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.all::<ToFree>((most,)).await.map_err(Fault::from) })
            })
            .await?;
        for (id,) in due {
            // One that the other part does not free stays due.
            match self.free(ctx, id).await {
                Ok(()) | Err(Fault::General(GeneralError::DependencyUnavailable { .. })) => {}
                Err(other) => return Err(other),
            }
        }
        Ok(())
    }
}
