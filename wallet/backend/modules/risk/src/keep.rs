// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An amount kept at a receiver for a short time (`RSK-098`, `RSK-099`). It is never taken.
//! The row is written before the part that restricts is asked, so that what a stopped call
//! left behind is freed again at its end.

use kit_contract::{Admitted, UuidText};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{CaseId, Instant};
use kit_money::Money;

use crate::cases::{self, Derived, conflict, staff};
use crate::fault::Fault;
use crate::once::{Once, first_answer, row, uuid};
use crate::queries::{
    AddKept, AddProlongation, FreeDueNow, Keepable, KeptByMovement, KeptByRestriction, LockKept,
    LockSubjects, Prolong, SetFree, SetKept, ToFree,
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

/// What the module has of one kept amount.
struct Held {
    reporter: String,
    wallet: String,
    report: String,
    amount: i64,
    state: String,
    /// Its end has passed, or it is due to be freed.
    over: bool,
    receiver: String,
}

/// The two persons of the staff, and the case they name.
struct Signers {
    persons: [String; 2],
    case: RowId,
}

async fn held_amount(ctx: &mut Context, id: RowId) -> Result<Held, Fault> {
    let found = ctx
        .read_boxed(|rx| {
            Box::pin(async move {
                rx.optional::<KeptByRestriction>((id,))
                    .await
                    .map_err(Fault::from)
            })
        })
        .await?;
    let (reporter, wallet, report, amount, _, state, over, receiver) =
        found.ok_or(Fault::General(GeneralError::NotFound))?;
    Ok(Held {
        reporter,
        wallet,
        report,
        amount,
        state,
        over,
        receiver,
    })
}

fn signers(
    admitted: &Admitted<op::ReleaseAmount>,
    request: &ReleaseAmountRequest,
) -> Result<Signers, Fault> {
    let (first, second) = staff(admitted)?;
    let second = second.filter(|s| *s != first);
    let second = second.ok_or(Fault::Own(RiskError::ConflictOfInterest))?;
    let case = request.case_id.ok_or(Fault::invalid("case_id"))?;
    Ok(Signers {
        persons: [first, second],
        case: RowId::new(case.to_bytes()),
    })
}

/// Only the case of this report, open or confirmed, and no person concerned.
async fn check_signers(
    bounds: &Boundaries,
    ctx: &mut Context,
    signers: &Signers,
    held: &Held,
) -> Result<(), Fault> {
    let parties = [held.reporter.clone(), held.receiver.clone()];
    let parties = &parties;
    bounds.step_boundary(Boundary::new(
        "risk.keep",
        "check_signers 1",
        Moment::BeforeChange,
    ));
    ctx.transaction_boxed(Cause::operation("risk.CheckSigners"), |tx| {
        Box::pin(async move {
            let found = cases::lock_row(tx, signers.case).await?;
            found
                .filter(|c| c.kind == "customer_report" && c.subject == held.report)
                .filter(|c| c.state != "decided" || c.result.as_deref() == Some("confirmed"))
                .ok_or(Fault::invalid("case_id"))?;
            let (own, related) = conflict(tx, &signers.persons, parties).await?;
            if own || related {
                return Err(Fault::Own(RiskError::ConflictOfInterest));
            }
            Ok(())
        })
    })
    .await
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
        let once = Once::of(admitted, &request)?;
        if let Some(first) = first_answer(&self.boundaries, ctx, &once, "risk.KeepAmount").await? {
            return Ok(first);
        }
        let currency = request.amount.currency();
        let (wanted, id, limits) = self.wanted(&request).await?;
        let (wanted, held) = (&wanted, &once);
        self.boundaries
            .step_boundary(Boundary::new("risk.keep", "keep 1", Moment::BeforeChange));
        let (asked, ends, done) = ctx
            .transaction_boxed(Cause::operation("risk.KeepAmount"), |tx| {
                Box::pin(async move {
                    held.start(tx).await?;
                    record(tx, wanted, id, limits).await
                })
            })
            .await?;
        let (found, ends) = if done {
            (asked, ends.0)
        } else {
            let found = self.place(ctx, id, &wanted.wallet, asked, ends.0).await?;
            (found, ends.0)
        };
        let response = kept(id, currency, found, ends)?;
        let (once, response) = (&once, &response);
        self.boundaries
            .step_boundary(Boundary::new("risk.keep", "keep 2", Moment::BeforeChange));
        let stored = ctx
            .transaction_boxed(Cause::operation("risk.AmountKept"), |tx| {
                Box::pin(async move {
                    if let Some(first) = once.first(tx).await? {
                        return Ok(Some(first));
                    }
                    if !done && tx.run::<SetKept>((id, found)).await? == 0 {
                        return Ok::<_, Fault>(None);
                    }
                    once.keep(tx, response).await?;
                    Ok(Some(response.clone()))
                })
            })
            .await?;
        if let Some(stored) = stored {
            return Ok(stored);
        }
        self.free(ctx, id).await?;
        Err(REFUSED)
    }

    /// Every condition of `RSK-098` that does not need the database.
    async fn wanted(
        &self,
        request: &KeepAmountRequest,
    ) -> Result<(Wanted, RowId, (i32, i32, i64)), Fault> {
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
        Ok((wanted, id, limits))
    }

    /// Asks the other part to restrict; returns what it restricted. What it cannot keep
    /// within what was asked is freed again.
    async fn place(
        &self,
        ctx: &mut Context,
        id: RowId,
        wallet: &str,
        asked: i64,
        ends: Instant,
    ) -> Result<i64, Fault> {
        let restriction = uuid(id);
        let found = self
            .ports
            .restrict_amount(&restriction, wallet, asked, ends)
            .await;
        let found = found.ok_or_else(away)?;
        if found <= 0 || found > asked {
            self.free(ctx, id).await?;
            return Err(REFUSED);
        }
        Ok(found)
    }

    /// Frees one amount: noted as due first, so that the job repeats what fails here.
    async fn free(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new("risk.keep", "free 1", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("risk.FreeDue"), |tx| {
            Box::pin(async move {
                tx.run::<FreeDueNow>((id,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        if !self.ports.free_amount(&uuid(id)).await {
            return Err(away());
        }
        self.boundaries
            .step_boundary(Boundary::new("risk.keep", "free 2", Moment::BeforeChange));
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
        let once = Once::of(admitted, &request)?;
        if let Some(first) =
            first_answer(&self.boundaries, ctx, &once, "risk.ReleaseAmount").await?
        {
            return Ok(first);
        }
        let response = self.change_kept(ctx, admitted, &request, &once).await?;
        let (once, response) = (&once, &response);
        self.boundaries.step_boundary(Boundary::new(
            "risk.keep",
            "release_kept 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("risk.ReleaseAmount"), |tx| {
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                once.keep(tx, response).await?;
                Ok::<_, Fault>(response.clone())
            })
        })
        .await
    }

    /// Who may change it, and the change itself.
    async fn change_kept(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReleaseAmount>,
        request: &ReleaseAmountRequest,
        once: &Once,
    ) -> Result<ReleaseAmountResponse, Fault> {
        let module = admitted.principal().calling_module();
        let trust = module.map(kit_contract::Module::name) == Some("trust");
        let id = row(request.restriction_id.as_str()).ok_or(Fault::invalid("restriction_id"))?;
        let held = held_amount(ctx, id).await?;
        let signers = if trust {
            if request.change != RiskKeepChange::Free {
                return Err(Fault::General(GeneralError::NotAllowed));
            }
            None
        } else {
            Some(signers(admitted, request)?)
        };
        if let Some(signers) = &signers {
            check_signers(&self.boundaries, ctx, signers, &held).await?;
        }
        let answer = |free, ends_at| ReleaseAmountResponse {
            restriction_id: request.restriction_id.clone(),
            free,
            ends_at,
        };
        if request.change == RiskKeepChange::Free {
            if held.state != "free" {
                self.boundaries.step_boundary(Boundary::new(
                    "risk.keep",
                    "change_kept 1",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::operation("risk.FreeAsked"), |tx| {
                    Box::pin(once.start(tx))
                })
                .await?;
                self.free(ctx, id).await?;
            }
            return Ok(answer(true, None));
        }
        let signers = signers.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let until = request.ends_at.ok_or(Fault::invalid("ends_at"))?;
        let reason = request.reason_code.as_str();
        self.prolong(ctx, id, &held, &signers, (until, reason), once)
            .await?;
        Ok(answer(false, Some(until)))
    }

    /// Notes the new end with its two persons, then tells the part that restricts.
    async fn prolong(
        &self,
        ctx: &mut Context,
        id: RowId,
        held: &Held,
        signers: &Signers,
        (until, reason): (Instant, &str),
        once: &Once,
    ) -> Result<(), Fault> {
        let now = self.clock.now().unix_millis();
        let latest = now.saturating_add(i64::from(MOST_SECONDS).saturating_mul(1_000));
        self.boundaries.step_boundary(Boundary::new(
            "risk.keep",
            "prolong 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("risk.ProlongAmount"), |tx| {
            Box::pin(async move {
                once.start(tx).await?;
                tx.lock::<LockKept>(&[id]).await?;
                // Read again under the lock: another call may have been first.
                let found = tx.optional::<KeptByRestriction>((id,)).await?;
                let (_, _, _, _, ends, state, over, _) = found.ok_or(Fault::Damaged)?;
                if state != "kept" || over {
                    return Err(REFUSED);
                }
                if until == ends.0 {
                    return Ok(());
                }
                if until <= ends.0 || until.unix_millis() > latest {
                    return Err(Fault::invalid("ends_at"));
                }
                let [first, second] = &signers.persons;
                let params = (id, At(until), signers.case, reason, &**first, &**second);
                let added = tx.run::<AddProlongation>(params).await?;
                if added == 0 || tx.run::<Prolong>((id, At(until))).await? == 0 {
                    return Err(REFUSED);
                }
                Ok(())
            })
        })
        .await?;
        let found = self
            .ports
            .restrict_amount(&uuid(id), &held.wallet, held.amount, until)
            .await;
        found.ok_or_else(away)?;
        // Freed while the other part was asked: it must not stay restricted.
        let after = held_amount(ctx, id).await?;
        if after.state != "kept" || after.over {
            self.free(ctx, id).await?;
            return Err(REFUSED);
        }
        Ok(())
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
