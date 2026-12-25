// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Automatic repayment (LND-060..062): the permission and its debits. A debit is recorded
//! before it is sent, only one of a loan is open, and an open one is asked about.

use kit_contract::{Principal, Wire};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::LoanId;

use crate::access::{Borrower, Wish};
use crate::application::changed;
use crate::fault::{Fault, refusal};
use crate::loan::Loan;
use crate::once::Once;
use crate::ports::{Known, Moved, Payment};
use crate::queries::{
    AutoEnding, AutoLoans, AutoOff, AutoOn, DebitsOfDay, EndDebit, InsertDebit, OpenDebit,
};
use crate::repayment::positions;
use crate::{LendingError, LendingModule, SetAutoRepaymentRequest, SetAutoRepaymentResponse};

const PAGE: i64 = 100;

/// One debit of a loan.
#[derive(Clone)]
struct Debit {
    date: String,
    slot: i32,
    amount: i64,
    floor: i64,
}

impl Debit {
    fn key(&self, loan: &Loan) -> String {
        format!("{}:{}:{}", loan.id, self.date, self.slot)
    }

    fn payment(&self, loan: &Loan) -> Result<Payment, Fault> {
        Ok(Payment {
            key: self.key(loan),
            kind: "loan_repayment",
            loan: loan.id()?,
            borrower: loan.borrower()?,
            account: loan.auto_source.clone().ok_or(Fault::Damaged)?,
            amount: loan.money(self.amount)?,
            fee: loan.money(0)?,
            floor: loan.money(self.floor)?,
            mandate: loan.mandate_ref.clone(),
        })
    }
}

/// How much a debit takes of what is due: never below the floor of the wallet, and a smaller
/// part only where the permission allows it (LND-062).
fn take(due: i64, available: i64, floor: i64, partial: bool) -> Option<i64> {
    let room = available.checked_sub(floor)?;
    let amount = due.min(room);
    (amount > 0 && (amount == due || partial)).then_some(amount)
}

impl LendingModule {
    async fn keep<A: Wire + Send + Sync + 'static>(
        &self,
        ctx: &mut Context,
        once: &Once,
        answer: A,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.SetAutoRepayment",
            "keep",
            Moment::BeforeStoring,
        ));
        let answer = std::sync::Arc::new(answer);
        ctx.transaction_boxed(Cause::operation("lending.SetAutoRepayment"), |tx| {
            let (once, answer) = (once.clone(), answer.clone());
            Box::pin(async move {
                if once.first::<A>(tx).await?.is_none() {
                    once.keep(tx, &*answer).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn switch_on(
        &self,
        ctx: &mut Context,
        who: Borrower,
        loan: &Loan,
        request: &SetAutoRepaymentRequest,
    ) -> Result<(), Fault> {
        let source = request.source_ref.as_ref().map(|s| s.as_str().to_owned());
        let source = source.filter(|s| s.starts_with("wal_"));
        let source = source.ok_or(Fault::invalid("sourceRef"))?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.SetAutoRepayment",
            "source",
            Moment::BeforeSending,
        ));
        match self.outside.parties.owns_target(who.id(), &source).await {
            Some(true) => {}
            Some(false) => return Err(Fault::invalid("sourceRef")),
            None => return Err(Fault::down()),
        }
        let partial = request.partial_allowed;
        let key = format!("{}:{source}:{partial}", loan.id);
        self.boundaries.step_boundary(Boundary::new(
            "lending.SetAutoRepayment",
            "mandate",
            Moment::BeforeSending,
        ));
        let movements = &self.outside.movements;
        let mandate = movements
            .put_mandate(&key, loan.id()?, &source, partial)
            .await;
        let mandate = mandate.ok_or_else(Fault::down)?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.SetAutoRepayment",
            "on",
            Moment::BeforeChange,
        ));
        let id = loan.id.clone();
        ctx.transaction_boxed(Cause::operation("lending.SetAutoRepayment"), |tx| {
            let (id, source, mandate) = (id.clone(), source.clone(), mandate.clone());
            Box::pin(async move {
                if tx.run::<AutoOn>((&id, &source, partial, &mandate)).await? != 1 {
                    return Err(LendingError::LoanClosed.into());
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Debits stop with the first transaction; the mandate is ended after it.
    async fn switch_off(&self, ctx: &mut Context, loan: &Loan) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.SetAutoRepayment",
            "off",
            Moment::BeforeChange,
        ));
        let id = loan.id.clone();
        ctx.transaction_boxed(Cause::operation("lending.SetAutoRepayment"), |tx| {
            let id = id.clone();
            Box::pin(async move {
                tx.run::<AutoEnding>((&id,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.end_mandate(ctx, loan).await
    }

    async fn end_mandate(&self, ctx: &mut Context, loan: &Loan) -> Result<(), Fault> {
        let Some(mandate) = &loan.mandate_ref else {
            return Ok(());
        };
        self.boundaries.step_boundary(Boundary::new(
            "lending.SetAutoRepayment",
            "end_mandate",
            Moment::BeforeSending,
        ));
        if self.outside.movements.end_mandate(mandate).await.is_none() {
            return Ok(());
        }
        self.boundaries.step_boundary(Boundary::new(
            "lending.SetAutoRepayment",
            "ended",
            Moment::BeforeStoring,
        ));
        let id = loan.id.clone();
        ctx.transaction_boxed(Cause::operation("lending.SetAutoRepayment"), |tx| {
            let id = id.clone();
            Box::pin(async move {
                tx.run::<AutoOff>((&id,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn set_auto(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &SetAutoRepaymentRequest,
        once: &Once,
    ) -> Result<SetAutoRepaymentResponse, Fault> {
        let who = Borrower::of(principal)?;
        self.check_right(who, Wish::Change).await?;
        let loan = self.loan(ctx, request.loan_id).await?;
        if who.id().to_string() != loan.borrower {
            return Err(Fault::not_found());
        }
        if request.enabled {
            if matches!(loan.state.as_str(), "repaid" | "cancelled" | "written_off") {
                return Err(LendingError::LoanClosed.into());
            }
            if loan.auto_state == "ending" {
                return Err(changed());
            }
            self.switch_on(ctx, who, &loan, request).await?;
        } else {
            self.switch_off(ctx, &loan).await?;
        }
        let answer = SetAutoRepaymentResponse {
            enabled: request.enabled,
        };
        self.keep(ctx, once, answer.clone()).await?;
        Ok(answer)
    }

    async fn auto_loans(&self, ctx: &mut Context) -> Result<Vec<LoanId>, Fault> {
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<AutoLoans>((PAGE,)).await?) })
            })
            .await?;
        let parsed = found.iter().map(|(id,)| LoanId::parse(id));
        parsed.collect::<Result<_, _>>().map_err(|_| Fault::Damaged)
    }

    /// Ends the mandates that the borrower ended and `movement` has not yet confirmed, and
    /// those of closed loans.
    pub(crate) async fn end_mandates(&self, ctx: &mut Context) -> Result<(), Fault> {
        for id in self.auto_loans(ctx).await? {
            let loan = self.loan(ctx, id).await?;
            if loan.auto_state == "ending" {
                self.end_mandate(ctx, &loan).await?;
            } else if matches!(loan.state.as_str(), "repaid" | "cancelled") {
                self.switch_off(ctx, &loan).await?;
            }
        }
        Ok(())
    }

    async fn end_debit(
        &self,
        ctx: &mut Context,
        loan: &Loan,
        debit: &Debit,
        state: &'static str,
    ) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new("lending.Debit", "end", Moment::BeforeStoring));
        let (id, debit) = (loan.id.clone(), debit.clone());
        ctx.transaction_boxed(Cause::operation("lending.Debit"), |tx| {
            let (id, debit) = (id.clone(), debit.clone());
            Box::pin(async move {
                let params = (&*id, &*debit.date, debit.slot, state);
                tx.run::<EndDebit>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Asks about a recorded debit, and sends it under the same key where `movement` never
    /// received it.
    async fn follow_debit(
        &self,
        ctx: &mut Context,
        loan: &Loan,
        debit: &Debit,
    ) -> Result<(), Fault> {
        let movements = &self.outside.movements;
        let key = debit.key(loan);
        self.boundaries.step_boundary(Boundary::new(
            "lending.Debit",
            "enquire",
            Moment::BeforeSending,
        ));
        let moved = match movements.enquire(&key).await {
            Some(Known::Is(moved)) => Some(moved),
            Some(Known::Absent) if loan.auto_state == "on" => {
                let payment = debit.payment(loan)?;
                self.boundaries.step_boundary(Boundary::new(
                    "lending.Debit",
                    "submit",
                    Moment::BeforeSending,
                ));
                movements.submit(payment).await
            }
            _ => None,
        };
        match moved {
            Some(Moved::Completed { movement, .. }) => {
                self.follow_repayment(ctx, movement)
                    .await
                    .map_err(|_| Fault::down())?;
                self.end_debit(ctx, loan, debit, "done").await
            }
            Some(Moved::Ended(_)) => self.end_debit(ctx, loan, debit, "failed").await,
            Some(Moved::Pending) | None => Ok(()),
        }
    }

    /// The debit that this slot asks for; nothing where none is due, one is open, or a late
    /// loan was already tried today.
    async fn new_debit(
        &self,
        ctx: &mut Context,
        loan: &Loan,
        slot: u8,
    ) -> Result<Option<Debit>, Fault> {
        if loan.auto_state != "on" || !matches!(loan.state.as_str(), "active" | "overdue") {
            return Ok(None);
        }
        let (rate, terms, _) = self.rate(loan).await?;
        let today = self.today()?;
        let due = positions(loan, rate, today)?
            .0
            .total()
            .ok_or(Fault::Damaged)?;
        let date = today.to_string();
        let pay_day = loan.schedule.iter().any(|line| line.pay == date);
        let (id, day) = (loan.id.clone(), date.clone());
        let tried = ctx
            .read_boxed(|rx| {
                let (id, day) = (id.clone(), day.clone());
                Box::pin(async move {
                    let found = rx.optional::<DebitsOfDay>((&id, &day)).await?;
                    Ok::<_, Fault>(found.map_or(0, |(count,)| count))
                })
            })
            .await?;
        if due <= 0 || (!pay_day && tried > 0) {
            return Ok(None);
        }
        let source = loan.auto_source.as_deref().ok_or(Fault::Damaged)?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.Debit",
            "available",
            Moment::BeforeSending,
        ));
        let available = self.outside.movements.available(source).await;
        let available = available.ok_or_else(Fault::down)?;
        let protected = terms
            .protected
            .iter()
            .find(|(c, _)| c.code() == loan.currency);
        let floor = protected.map_or(0, |(_, amount)| *amount);
        let amount = take(due, available, floor, loan.auto_partial);
        Ok(amount.map(|amount| Debit {
            date,
            slot: slot.into(),
            amount,
            floor,
        }))
    }

    async fn record_debit(
        &self,
        ctx: &mut Context,
        loan: &Loan,
        debit: &Debit,
    ) -> Result<bool, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.Debit",
            "record",
            Moment::BeforeChange,
        ));
        let (id, debit) = (loan.id.clone(), debit.clone());
        ctx.transaction_boxed(Cause::operation("lending.Debit"), |tx| {
            let (id, debit) = (id.clone(), debit.clone());
            Box::pin(async move {
                let params = (&*id, &*debit.date, debit.slot, debit.amount, debit.floor);
                Ok::<_, Fault>(tx.run::<InsertDebit>(params).await? == 1)
            })
        })
        .await
    }

    async fn debit(&self, ctx: &mut Context, id: LoanId, slot: u8) -> Result<(), Fault> {
        let loan = self.loan(ctx, id).await?;
        let key = loan.id.clone();
        let open = ctx
            .read_boxed(|rx| {
                let key = key.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<OpenDebit>((&key,)).await?) })
            })
            .await?;
        if let Some((date, slot, amount, floor)) = open {
            let debit = Debit {
                date,
                slot,
                amount,
                floor,
            };
            return self.follow_debit(ctx, &loan, &debit).await;
        }
        let Some(debit) = self.new_debit(ctx, &loan, slot).await? else {
            return Ok(());
        };
        if self.record_debit(ctx, &loan, &debit).await? {
            self.follow_debit(ctx, &loan, &debit).await?;
        }
        Ok(())
    }

    /// The automatic debits of one hour of `lending.debitHours` (LND-061), numbered from 0.
    /// Running a slot again takes nothing twice.
    ///
    /// # Errors
    /// Where a part or the database does not answer; the slot is run again.
    pub async fn run_debits(
        &self,
        ctx: &mut Context,
        slot: u8,
    ) -> Result<(), kit_contract::Refusal<LendingError>> {
        let mut first = Ok(());
        for id in self.auto_loans(ctx).await.map_err(refusal)? {
            first = first.and(self.debit(ctx, id, slot).await);
        }
        first.map_err(refusal)
    }
}
