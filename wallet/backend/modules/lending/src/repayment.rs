// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.PrepareRepayment` and the booking of a repayment (LND-063..066). The quote and the
//! booking use the same rows of accrual; booking takes the lock of the loan.

use std::sync::Arc;

use jiff::civil::Date;
use kit_contract::{Caller, PersonalText, Principal};
use kit_db::{Cause, Context, Tx};
use kit_events::write;
use kit_flow::{Boundary, Moment};
use kit_ids::{LoanId, MovementId};

use crate::access::{Borrower, Wish};
use crate::accrual::{Owed, Rate, Step, accrue, allocate, unpaid};
use crate::application::changed;
use crate::fault::{Fault, refusal};
use crate::lender::able;
use crate::loan::{Loan, read_loan};
use crate::modes::Capability;
use crate::offer::date;
use crate::penalty::{Penalty, charge, penalise, take_back};
use crate::ports::{Paid, Payment, Received};
use crate::product::{Product, Terms};
use crate::queries::{
    Allocated, ExcessReturned, ExcessWaiting, InsertAccrual, InsertAllocation, LockBorrower,
    SetState,
};
use crate::schedule::{daily_interest, to_post};
use crate::{
    LendingError, LendingEvent, LendingInterestMethod, LendingModule, LendingRepaid,
    PrepareRepaymentRequest, PrepareRepaymentResponse,
};

const PAGE: i64 = 100;

pub(crate) fn rate_of(product: &Product) -> Rate {
    let declining = product.interest == LendingInterestMethod::Declining;
    Rate(
        declining.then_some((product.yearly_rate, product.day_count)),
        Penalty::of(product),
    )
}

/// What is owed after the rows of accrual are written.
fn after(loan: &Loan, steps: &[Step], principal: i64) -> Owed {
    let mut owed = Owed {
        costs: loan.costs_due,
        penalty: loan.penalty_due,
        interest: loan.interest_due,
        principal,
    };
    for step in steps {
        owed.interest = owed.interest.saturating_add(step.posted);
        owed.costs = owed.costs.saturating_add(step.costs);
    }
    owed
}

/// Everything that is due on a day, and the amount that settles the loan on it.
pub(crate) fn positions(loan: &Loan, rate: Rate, today: Date) -> Result<(Owed, Owed), Fault> {
    let from = date(loan.accrued_to.as_deref().ok_or(Fault::Damaged)?)?;
    let to = today.max(from);
    let late = accrue(loan, rate, to, false)?;
    let mut due = after(loan, &late, unpaid(loan, |pay| pay <= to)?);
    // The penalty up to the day that no day-end has charged yet.
    let penalty = charge(loan, rate.1, to)?.map_or(0, |c| c.amount);
    due.penalty = due.penalty.saturating_add(penalty);
    let whole = accrue(loan, rate, to, true)?;
    let mut settle = after(loan, &whole, loan.outstanding);
    settle.penalty = settle.penalty.saturating_add(penalty);
    Ok((due, settle))
}

/// What can be paid on a loan.
struct Quotable {
    loan: Loan,
    terms: Arc<Terms>,
    due: Owed,
    settle: Owed,
    partial: bool,
}

fn open_for_payment(loan: &Loan) -> Result<(), Fault> {
    match loan.state.as_str() {
        "active" | "overdue" | "restructured" | "written_off" => Ok(()),
        "repaid" | "cancelled" => Err(LendingError::LoanClosed.into()),
        _ => Err(changed()),
    }
}

/// Whether a scheduled amount is unpaid after its pay date.
pub(crate) fn late(loan: &Loan, today: Date) -> Result<bool, Fault> {
    if unpaid(loan, |pay| pay < today)? > 0 {
        return Ok(true);
    }
    let mut not_yet = 0_i64;
    let mut past = false;
    let counted = date(loan.accrued_to.as_deref().ok_or(Fault::Damaged)?)?;
    for line in &loan.schedule {
        let (due, pay) = (date(&line.due)?, date(&line.pay)?);
        past |= pay < today;
        if due <= counted && pay >= today {
            not_yet = not_yet.saturating_add(line.interest);
        }
    }
    let closed = loan.interest_due.saturating_sub(loan.period_posted);
    Ok(past && closed > not_yet)
}

/// The first letter of each word of a name, and nothing of its length (LND-067).
pub(crate) fn masked(name: &str) -> String {
    let words = name.split_whitespace().take(4);
    let masked = words.filter_map(|word| word.chars().next().map(|first| format!("{first}***")));
    masked.collect::<Vec<_>>().join(" ")
}

/// What a booking needs beside the loan.
struct Booking {
    movement: MovementId,
    paid: Received,
    terms: Arc<Terms>,
    today: Date,
}

pub(crate) async fn write_accrual(
    tx: &mut Tx<'_>,
    id: &str,
    step: &Step,
    correction: bool,
) -> Result<(), Fault> {
    let params = (
        id,
        &*step.on.to_string(),
        correction,
        &*step.fraction.to_string(),
        step.posted,
        step.costs,
        step.closes,
    );
    tx.run::<InsertAccrual>(params).await?;
    Ok(())
}

/// Takes back the interest that was counted on principal after the day on which it was paid
/// (LND-066), as far as it is still owed.
fn correction(loan: &Loan, rate: Rate, on: Date, principal: i64) -> Result<Option<Step>, Fault> {
    let counted = date(loan.accrued_to.as_deref().ok_or(Fault::Damaged)?)?;
    let Some((rate, count)) = rate
        .0
        .filter(|_| on < counted && principal > 0 && loan.state != "written_off")
    else {
        return Ok(None);
    };
    let days = count.days(on, counted).map_err(|_| Fault::Damaged)?;
    let daily = daily_interest(principal, rate, count).map_err(|_| Fault::Damaged)?;
    let less = daily.saturating_mul(days.into());
    let before: u128 = loan.period_fraction.parse().map_err(|_| Fault::Damaged)?;
    let fraction = before.saturating_sub(less);
    let rounded = to_post(fraction, 0).map_err(|_| Fault::Damaged)?;
    let posted = rounded
        .saturating_sub(loan.period_posted)
        .min(0)
        .max(0_i64.saturating_sub(loan.interest_due));
    Ok(Some(Step {
        on: counted,
        fraction,
        posted,
        costs: 0,
        closes: false,
    }))
}

/// The state that follows from the balances.
async fn restate(tx: &mut Tx<'_>, id: &str, today: Date) -> Result<(), Fault> {
    let loan = read_loan(tx, id).await?;
    // A written off loan stays so; what is paid on it only lessens the claim.
    if loan.state == "written_off" {
        return Ok(());
    }
    let owed = (
        loan.outstanding,
        loan.interest_due,
        loan.penalty_due,
        loan.costs_due,
    );
    let state = if owed == (0, 0, 0, 0) {
        "repaid"
    } else if loan.state == "overdue" && !late(&loan, today)? {
        "active"
    } else {
        return Ok(());
    };
    if tx.run::<SetState>((id, state)).await? == 1 && state == "repaid" {
        let event = LendingEvent::Repaid(LendingRepaid {
            loan_id: loan.id()?,
            party_id: loan.borrower()?,
        });
        write(tx, id, &event).await?;
    }
    Ok(())
}

/// Accrues to the day of authorisation, divides the payment and writes both, under the lock
/// of the loan. A movement that was booked is not booked again.
async fn book(tx: &mut Tx<'_>, made: &Booking) -> Result<(), Fault> {
    let id = made.paid.loan.to_string();
    let movement = made.movement.to_string();
    // Orders all that changes the debt of one borrower; the loan is read after the lock.
    let borrower = read_loan(tx, &id).await?.borrower;
    tx.optional::<LockBorrower>((&borrower,)).await?;
    if tx.optional::<Allocated>((&movement,)).await?.is_some() {
        return Ok(());
    }
    let mut loan = read_loan(tx, &id).await?;
    if made.paid.amount.currency().code() != loan.currency {
        return Err(Fault::invalid("amount"));
    }
    let amount = made.paid.amount.minor_units();
    let on = made.paid.authorised_on;
    let mut paid = Owed::default();
    let mut excess = amount;
    let product = made.terms.version(&loan.product_code, loan.product_version);
    let rate = rate_of(product.ok_or(LendingError::ProductNotAvailable)?);
    if open_for_payment(&loan).is_ok() {
        // What was charged for days after the payment is taken back, what was due before it
        // is charged, both before the payment is divided (LND-066, LND-082).
        take_back(tx, &loan, on).await?;
        loan = read_loan(tx, &id).await?;
        penalise(tx, &loan, rate.1, on).await?;
        loan = read_loan(tx, &id).await?;
        let counted = date(loan.accrued_to.as_deref().ok_or(Fault::Damaged)?)?;
        let (due, settle) = positions(&loan, rate, on)?;
        let whole = amount > due.total().ok_or(Fault::Damaged)?;
        if on > counted {
            for step in accrue(&loan, rate, on, whole)? {
                write_accrual(tx, &id, &step, false).await?;
            }
            loan = read_loan(tx, &id).await?;
        }
        let owed = Owed {
            costs: loan.costs_due,
            penalty: loan.penalty_due,
            interest: loan.interest_due.min(settle.interest),
            principal: loan.outstanding,
        };
        (paid, excess) = allocate(amount, &owed, &made.terms.allocation_order);
    }
    let row = serde_json::json!({
        "movement_id": movement, "loan_id": id, "currency": loan.currency, "amount": amount,
        "costs": paid.costs, "penalty": paid.penalty, "interest": paid.interest,
        "principal": paid.principal, "excess": excess, "effective_date": on.to_string(),
        "source_ref": made.paid.source, "recovery": made.paid.kind == Paid::Recovery,
    })
    .to_string();
    tx.run::<InsertAllocation>((&row,)).await?;
    if paid != Owed::default() {
        if let Some(step) = correction(&loan, rate, on, paid.principal)? {
            write_accrual(tx, &id, &step, true).await?;
        }
        restate(tx, &id, made.today).await?;
        crate::shortening::shorten(tx, &id, rate, on).await?;
    }
    Ok(())
}

impl LendingModule {
    pub(crate) fn today(&self) -> Result<Date, Fault> {
        let now = self.outside.clock.now();
        self.outside.calendar.date_of(now).ok_or_else(Fault::down)
    }

    pub(crate) async fn rate(&self, loan: &Loan) -> Result<(Rate, Arc<Terms>, Product), Fault> {
        let terms = self.terms().await?;
        let product = terms.version(&loan.product_code, loan.product_version);
        let product = product.ok_or(LendingError::ProductNotAvailable)?.clone();
        Ok((rate_of(&product), terms, product))
    }

    /// What a loan owes now, by this module or by the lender that keeps it (LND-069).
    async fn quotable(
        &self,
        ctx: &mut Context,
        loan: Loan,
        asked: Option<kit_money::Money>,
        other: bool,
    ) -> Result<Quotable, Fault> {
        let today = self.today()?;
        if !self.terms().await?.connected {
            open_for_payment(&loan)?;
            let (rate, terms, product) = self.rate(&loan).await?;
            let (due, settle) = positions(&loan, rate, today)?;
            let partial = product.partial_repayment;
            return Ok(Quotable {
                loan,
                terms,
                due,
                settle,
                partial,
            });
        }
        // Only an answer of now says what is owed at the lender.
        let shown = self.copied(ctx, loan, 0, true).await?;
        open_for_payment(&shown.loan)?;
        let (due, whole) = shown.positions(today)?;
        let (_, terms, product) = self.rate(&shown.loan).await?;
        if asked.is_none() && !other {
            able(&terms, Capability::EarlySettlementQuote)?;
        }
        let total = due.total().ok_or(Fault::Damaged)?;
        if asked.is_some_and(|asked| asked.minor_units() != total) {
            able(&terms, Capability::PartialRepayment)?;
        }
        Ok(Quotable {
            loan: shown.loan,
            due,
            settle: match whole {
                Some(whole) => whole,
                // Without a quote of the lender nothing above what is due is taken.
                None if asked.is_some() || other => due,
                None => return Err(LendingError::ProviderUnavailable.into()),
            },
            partial: product.partial_repayment,
            terms,
        })
    }

    /// The borrower sees the parts. An agent and another person see only the amount due and
    /// a masked name (LND-067).
    pub(crate) async fn quote(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &PrepareRepaymentRequest,
    ) -> Result<PrepareRepaymentResponse, Fault> {
        let who = if principal.caller() == Caller::Agent {
            None
        } else {
            let who = Borrower::of(principal)?;
            self.check_right(who, Wish::Read).await?;
            Some(who)
        };
        let loan = self.loan(ctx, request.loan_id).await?;
        let other = who.is_none_or(|who| who.id().to_string() != loan.borrower);
        let Quotable {
            loan,
            terms,
            due,
            settle,
            partial,
        } = self.quotable(ctx, loan, request.amount, other).await?;
        let due_total = due.total().ok_or(Fault::Damaged)?;
        let settlement = settle.total().ok_or(Fault::Damaged)?;
        let mut shown = settle;
        if let Some(asked) = request.amount {
            if asked.currency().code() != loan.currency || asked.minor_units() <= 0 {
                return Err(Fault::invalid("amount"));
            }
            // Another payer learns nothing of the whole debt.
            let most = if other { due_total } else { settlement };
            if asked.minor_units() > most {
                return Err(LendingError::AboveSettlement.into());
            }
            if asked.minor_units() < due_total && !partial {
                return Err(LendingError::PartialNotAllowed.into());
            }
            let owed = if asked.minor_units() > due_total {
                settle
            } else {
                due
            };
            shown = allocate(asked.minor_units(), &owed, &terms.allocation_order).0;
        }
        let mut total = shown.total().ok_or(Fault::Damaged)?;
        let mut borrower_name = None;
        if other {
            (shown, total) = (Owed::default(), due_total);
            self.boundaries.step_boundary(Boundary::new(
                "lending.PrepareRepayment",
                "name",
                Moment::BeforeSending,
            ));
            let name = self.outside.parties.name(loan.borrower()?).await;
            borrower_name = Some(PersonalText::new(masked(&name.ok_or_else(Fault::down)?)));
        }
        Ok(PrepareRepaymentResponse {
            total: loan.money(total)?,
            principal: loan.money(shown.principal)?,
            interest: loan.money(shown.interest)?,
            penalty: loan.money(shown.penalty)?,
            costs: loan.money(shown.costs)?,
            due_now: Some(loan.money(due_total)?),
            as_of: self.outside.clock.now(),
            borrower_name,
        })
    }

    async fn booked(&self, ctx: &mut Context, movement: MovementId) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.Repayment",
            "enquire",
            Moment::BeforeSending,
        ));
        let found = self.outside.movements.repayment(movement).await;
        let Some(paid) = found.ok_or_else(Fault::down)? else {
            return Ok(());
        };
        // A lender keeps the loan and books it; there is nothing to divide here (LND-069).
        if self.terms().await?.connected {
            return Ok(());
        }
        let today = self.today()?;
        if paid.amount.minor_units() <= 0 || paid.authorised_on > today {
            return Err(Fault::invalid("movement"));
        }
        let terms = self.terms().await?;
        let made = Arc::new(Booking {
            movement,
            paid,
            terms,
            today,
        });
        self.boundaries.step_boundary(Boundary::new(
            "lending.Repayment",
            "book",
            Moment::BeforeStoring,
        ));
        if made.paid.kind == Paid::Cancellation {
            return self.cancelled(ctx, movement, &made.paid).await;
        }
        ctx.transaction_boxed(Cause::operation("lending.Repayment"), |tx| {
            let made = Arc::clone(&made);
            Box::pin(async move { book(tx, &made).await })
        })
        .await
    }

    /// Books a `loan_repayment` on `movement.completed`. The event only names the movement;
    /// what was paid is asked of `movement`.
    ///
    /// # Errors
    /// Where `movement` or the database does not answer; it is asked again later.
    pub async fn follow_repayment(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<(), kit_contract::Refusal<LendingError>> {
        self.booked(ctx, movement).await.map_err(refusal)
    }

    /// Gives back what was paid above the debt (LND-064), under a key of the movement.
    pub(crate) async fn return_excess(&self, ctx: &mut Context) -> Result<(), Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ExcessWaiting>((PAGE,)).await?) })
            })
            .await?;
        for (movement, loan, excess, source) in waiting {
            let loan = self
                .loan(ctx, LoanId::parse(&loan).map_err(|_| Fault::Damaged)?)
                .await?;
            let key = format!("{movement}:excess");
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "excess",
                Moment::BeforeSending,
            ));
            let movements = &self.outside.movements;
            let known = match movements.enquire(&key).await {
                Some(crate::ports::Known::Is(moved)) => Some(moved),
                Some(crate::ports::Known::Absent) => {
                    let payment = Payment {
                        key: key.clone(),
                        kind: "loan_excess_return",
                        loan: loan.id()?,
                        borrower: loan.borrower()?,
                        account: source,
                        amount: loan.money(excess)?,
                        fee: loan.money(0)?,
                        floor: loan.money(0)?,
                        mandate: None,
                    };
                    self.boundaries.step_boundary(Boundary::new(
                        "lending.Upkeep",
                        "excess_submit",
                        Moment::BeforeSending,
                    ));
                    movements.submit(payment).await
                }
                None => None,
            };
            if matches!(known, Some(crate::ports::Moved::Completed { .. })) {
                self.boundaries.step_boundary(Boundary::new(
                    "lending.Upkeep",
                    "excess_returned",
                    Moment::BeforeStoring,
                ));
                ctx.transaction_boxed(Cause::operation("lending.Excess"), |tx| {
                    let movement = movement.clone();
                    Box::pin(async move {
                        tx.run::<ExcessReturned>((&movement,)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
        }
        Ok(())
    }
}
