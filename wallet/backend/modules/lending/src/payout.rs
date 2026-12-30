// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The payout (LND-040..043): one movement under the loan as its key. While its outcome is not
//! known the loan stays `disbursing` and is only asked about.

use std::sync::Arc;

use jiff::Unit;
use jiff::civil::Date;
use kit_contract::{Code, Refusal};
use kit_db::{Cause, Context, Tx};
use kit_events::write;
use kit_flow::{Boundary, Moment};
use kit_ids::{LoanId, MovementId};

use crate::fault::{Fault, refusal};
use crate::lender::Kept;
use crate::loan::{Loan, read_loan};
use crate::modes::PaysOut;
use crate::offer::{Line, date, lines};
use crate::ports::{Known, Moved, Payment};
use crate::queries::{Activate, PayoutFailed, StartPayout, WaitingPayouts};
use crate::schedule::schedule_moved;
use crate::{
    LendingDisbursed, LendingDisbursementFailed, LendingError, LendingEvent, LendingModule,
};

const PAGE: i64 = 100;

/// What the outcome of a payout writes.
#[derive(Clone)]
pub(crate) enum End {
    Paid(MovementId, Date, String),
    Failed(&'static str),
}

pub(crate) async fn finish(tx: &mut Tx<'_>, id: &str, end: &End) -> Result<(), Fault> {
    let loan = read_loan(tx, id).await?;
    let changed = match end {
        End::Paid(movement, on, schedule) => {
            let params = (id, &*movement.to_string(), &*on.to_string(), &**schedule);
            tx.run::<Activate>(params).await?
        }
        End::Failed(code) => tx.run::<PayoutFailed>((id, code)).await?,
    };
    // A second report of the same end finds nothing to change and tells nothing.
    if changed != 1 {
        return Ok(());
    }
    let (loan_id, party_id) = (loan.id()?, loan.borrower()?);
    let event = match end {
        End::Paid(movement, ..) => LendingEvent::Disbursed(LendingDisbursed {
            loan_id,
            party_id,
            amount: loan.money(loan.principal)?,
            movement_id: *movement,
        }),
        End::Failed(code) => LendingEvent::DisbursementFailed(LendingDisbursementFailed {
            loan_id,
            party_id,
            reason_code: Code::parse(code).map_err(|_| Fault::Damaged)?,
        }),
    };
    write(tx, id, &event).await?;
    Ok(())
}

/// Cuts interest from the last instalments until the total cost is at most that of the offer.
fn cap(schedule: &mut [Line], mut over: i64) {
    for line in schedule.iter_mut().rev() {
        if over <= 0 {
            return;
        }
        let cut = line.interest.min(over);
        line.interest = line.interest.saturating_sub(cut);
        line.capped |= cut > 0;
        over = over.saturating_sub(cut);
    }
}

impl LendingModule {
    /// The schedule of a loan that was paid out on this date (LND-043).
    async fn paid_schedule(&self, loan: &Loan, on: Date) -> Result<Vec<Line>, Fault> {
        let planned = date(&loan.planned_payout)?;
        if on == planned {
            return Ok(loan.schedule.clone());
        }
        let terms = self.terms().await?;
        let product = terms.version(&loan.product_code, loan.product_version);
        let product = product.ok_or(LendingError::ProductNotAvailable)?;
        let first = jiff::Span::new().days(i64::from(loan.first_due_days));
        let first = planned.checked_add(first).map_err(|_| Fault::Damaged)?;
        let plan = product
            .plan(loan.principal, loan.term, planned, first)
            .ok_or(Fault::Damaged)?;
        let moved = planned.until((Unit::Day, on)).map_err(|_| Fault::Damaged)?;
        let calendar = &self.outside.calendar;
        let made = schedule_moved(&plan, moved.get_days().into(), |d| calendar.business(d));
        let made = made.map_err(|_| Fault::Damaged)?;
        let mut schedule = lines(&made);
        cap(
            &mut schedule,
            made.total_cost.saturating_sub(loan.total_cost),
        );
        Ok(schedule)
    }

    /// Ends the payout; `at_lender` is the schedule of a loan that a lender keeps.
    async fn settle(
        &self,
        ctx: &mut Context,
        loan: &Loan,
        moved: Moved,
        at_lender: Option<Vec<Line>>,
    ) -> Result<(), Fault> {
        let end = match moved {
            Moved::Pending => return Ok(()),
            Moved::Ended(code) => {
                if at_lender.is_some() {
                    // The lender still keeps a loan that nobody has received.
                    self.outside.signals.raise("lending.madeNotPaid", &loan.id);
                }
                End::Failed(code)
            }
            Moved::Completed { movement, on } => {
                let schedule = match at_lender {
                    Some(lines) => lines,
                    None => self.paid_schedule(loan, on).await?,
                };
                let text = serde_json::to_string(&schedule);
                End::Paid(movement, on, text.map_err(|_| Fault::Damaged)?)
            }
        };
        self.boundaries.step_boundary(Boundary::new(
            "lending.Payout",
            "finish",
            Moment::BeforeStoring,
        ));
        let (id, end) = (loan.id.clone(), Arc::new(end));
        ctx.transaction_boxed(Cause::operation("lending.Payout"), |tx| {
            let (id, end) = (id.clone(), Arc::clone(&end));
            Box::pin(async move { finish(tx, &id, &end).await })
        })
        .await
    }

    /// Whether the money for the payout is here: that of a lender that pays out has to arrive.
    async fn funded(&self, loan: &Loan, made: &Kept) -> Result<bool, Fault> {
        if self.terms().await?.pays_out == PaysOut::WalletSystem {
            return Ok(true);
        }
        let reference = made.reference.as_deref().ok_or(Fault::Damaged)?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.Payout",
            "arrived",
            Moment::BeforeSending,
        ));
        let amount = loan.money(loan.paid_out)?;
        let arrived = self.outside.movements.arrived(reference, amount).await;
        Ok(arrived == Some(true))
    }

    async fn advance(&self, ctx: &mut Context, id: LoanId) -> Result<(), Fault> {
        let loan = self.loan(ctx, id).await?;
        if loan.state == "accepted" {
            // Recorded before anything is sent: from here the money may be on its way.
            self.boundaries.step_boundary(Boundary::new(
                "lending.Payout",
                "start",
                Moment::BeforeChange,
            ));
            let id = loan.id.clone();
            let started = ctx
                .transaction_boxed(Cause::operation("lending.Payout"), |tx| {
                    let id = id.clone();
                    Box::pin(async move { Ok::<_, Fault>(tx.run::<StartPayout>((&id,)).await?) })
                })
                .await?;
            // Cancelled or started elsewhere meanwhile: nothing is sent on this reading.
            if started != 1 {
                return Ok(());
            }
        } else if loan.state != "disbursing" {
            return Ok(());
        }
        let mut at_lender = None;
        if let Some(kept) = self.kept(ctx, &loan.id).await? {
            let Some(made) = self.created(ctx, &loan, kept).await? else {
                return Ok(());
            };
            if !self.funded(&loan, &made).await? {
                return Ok(());
            }
            at_lender = made.lines;
        }
        let movements = &self.outside.movements;
        self.boundaries.step_boundary(Boundary::new(
            "lending.Payout",
            "enquire",
            Moment::BeforeSending,
        ));
        let moved = match movements.enquire(&loan.id).await {
            None => return Ok(()),
            Some(Known::Is(moved)) => Some(moved),
            Some(Known::Absent) => {
                let payment = Payment {
                    key: loan.id.clone(),
                    kind: "loan_disbursement",
                    loan: loan.id()?,
                    borrower: loan.borrower()?,
                    account: loan.payout_target.clone(),
                    amount: loan.money(loan.paid_out)?,
                    fee: loan.money(loan.principal.saturating_sub(loan.paid_out))?,
                    floor: loan.money(0)?,
                    mandate: None,
                };
                self.boundaries.step_boundary(Boundary::new(
                    "lending.Payout",
                    "submit",
                    Moment::BeforeSending,
                ));
                movements.submit(payment).await
            }
        };
        match moved {
            Some(moved) => self.settle(ctx, &loan, moved, at_lender).await,
            None => Ok(()),
        }
    }

    /// Takes the payout of a loan as far as `movement` says: called after the acceptance, on
    /// `movement.completed` and by the upkeep. What an event says is not believed; `movement`
    /// is asked.
    ///
    /// # Errors
    /// Where the database does not answer.
    pub async fn follow_payout(
        &self,
        ctx: &mut Context,
        loan: LoanId,
    ) -> Result<(), Refusal<LendingError>> {
        self.advance(ctx, loan).await.map_err(refusal)
    }

    pub(crate) async fn follow_payouts(&self, ctx: &mut Context) -> Result<(), Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<WaitingPayouts>((PAGE,)).await?) })
            })
            .await?;
        let mut first = Ok(());
        for (id,) in waiting {
            let id = LoanId::parse(&id).map_err(|_| Fault::Damaged)?;
            first = first.and(self.advance(ctx, id).await);
        }
        first
    }
}
