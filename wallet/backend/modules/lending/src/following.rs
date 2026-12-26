// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What follows a day-end outside the database: postings, the change of the allowance,
//! reminders, and the death of a borrower (LND-081, LND-083, LND-087).

use kit_contract::Refusal;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{LoanId, PartyId};
use kit_money::{Currency, Money};

use crate::accrual::unpaid;
use crate::fault::{Fault, refusal};
use crate::offer::date;
use crate::ports::{Known, Moved, Payment};
use crate::product::Terms;
use crate::queries::{
    AllowanceBooked, EndPosting, FreezeLoans, LockBorrower, OpenAllowances, OpenPostings,
    OpenRefunds, OpenReminders, RefundReturned, ReminderSent,
};
use crate::{LendingError, LendingModule};

const PAGE: i64 = 100;

/// The end of a movement as a state of a posting; nothing while it is not known.
fn end(moved: Option<Moved>) -> Option<&'static str> {
    match moved? {
        Moved::Completed { .. } => Some("done"),
        Moved::Ended(_) => Some("failed"),
        Moved::Pending => None,
    }
}

impl LendingModule {
    /// Books accrued interest, fees and penalties, each once under its own key.
    pub(crate) async fn post_charges(&self, ctx: &mut Context) -> Result<(), Fault> {
        let open = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenPostings>((PAGE,)).await?) })
            })
            .await?;
        for (loan, origin, number, account, amount) in open {
            let key = format!("{loan}:{origin}:{number}");
            let id = LoanId::parse(&loan).map_err(|_| Fault::Damaged)?;
            let held = self.loan(ctx, id).await?;
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "posting",
                Moment::BeforeSending,
            ));
            let movements = &self.outside.movements;
            let moved = match movements.enquire(&key).await {
                Some(Known::Is(moved)) => Some(moved),
                Some(Known::Absent) => {
                    let back = if amount < 0 { "_back" } else { "" };
                    let amount = amount.checked_abs().ok_or(Fault::Damaged)?;
                    let payment = Payment {
                        key: key.clone(),
                        kind: if origin == "writeoff" {
                            "loan_writeoff"
                        } else {
                            "interest"
                        },
                        loan: id,
                        borrower: held.borrower()?,
                        account: format!("{account}{back}"),
                        amount: held.money(amount)?,
                        fee: held.money(0)?,
                        floor: held.money(0)?,
                        mandate: None,
                    };
                    self.boundaries.step_boundary(Boundary::new(
                        "lending.Upkeep",
                        "posting_submit",
                        Moment::BeforeSending,
                    ));
                    movements.submit(payment).await
                }
                None => None,
            };
            let Some(state) = end(moved) else { continue };
            if state == "failed" {
                // Raised before it is stored, so that a stop between loses no signal.
                self.boundaries.step_boundary(Boundary::new(
                    "lending.Upkeep",
                    "posting_alert",
                    Moment::BeforeSending,
                ));
                self.outside.signals.raise("lending.postingFailed", &key);
            }
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "posted",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(Cause::operation("lending.Posting"), |tx| {
                let (loan, origin) = (loan.clone(), origin.clone());
                Box::pin(async move {
                    tx.run::<EndPosting>((&loan, &origin, number, state))
                        .await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// Gives back what was paid on a loan that was confirmed as fraud (LND-094), each once.
    pub(crate) async fn refund(&self, ctx: &mut Context) -> Result<(), Fault> {
        let open = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenRefunds>((PAGE,)).await?) })
            })
            .await?;
        for (movement, loan, amount, source) in open {
            let key = format!("{movement}:refund");
            let id = LoanId::parse(&loan).map_err(|_| Fault::Damaged)?;
            let held = self.loan(ctx, id).await?;
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "refund",
                Moment::BeforeSending,
            ));
            let movements = &self.outside.movements;
            let moved = match movements.enquire(&key).await {
                Some(Known::Is(moved)) => Some(moved),
                Some(Known::Absent) => {
                    let payment = Payment {
                        key: key.clone(),
                        kind: "loan_fraud_return",
                        loan: id,
                        borrower: held.borrower()?,
                        account: source,
                        amount: held.money(amount)?,
                        fee: held.money(0)?,
                        floor: held.money(0)?,
                        mandate: None,
                    };
                    self.boundaries.step_boundary(Boundary::new(
                        "lending.Upkeep",
                        "refund_submit",
                        Moment::BeforeSending,
                    ));
                    movements.submit(payment).await
                }
                None => None,
            };
            if !matches!(moved, Some(Moved::Completed { .. })) {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "refunded",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(Cause::operation("lending.Refund"), |tx| {
                let movement = movement.clone();
                Box::pin(async move {
                    tx.run::<RefundReturned>((&movement,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// Books each released change of the allowance, the oldest date first.
    pub(crate) async fn post_allowance(&self, ctx: &mut Context) -> Result<(), Fault> {
        let open = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenAllowances>((PAGE,)).await?) })
            })
            .await?;
        for (on, currency, change) in open {
            let key = format!("provision:{currency}:{on}");
            let code = Currency::parse(&currency).map_err(|_| Fault::Damaged)?;
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "provision",
                Moment::BeforeSending,
            ));
            let movements = &self.outside.movements;
            let moved = match movements.enquire(&key).await {
                Some(Known::Is(moved)) => Some(moved),
                Some(Known::Absent) => movements.provision(&key, Money::new(code, change)).await,
                None => None,
            };
            if !matches!(moved, Some(Moved::Completed { .. })) {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "provisioned",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(Cause::operation("lending.Provision"), |tx| {
                let (on, currency) = (on.clone(), currency.clone());
                Box::pin(async move {
                    tx.run::<AllowanceBooked>((&on, &currency)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// Whether the borrower may be contacted now: never outside 08:00 to 20:00, whatever is
    /// configured.
    pub(crate) fn in_window(&self, terms: &Terms) -> bool {
        let now = self.outside.clock.now();
        let minute = self.outside.calendar.minute_of_day(now);
        let (from, to) = terms.reminder_window;
        minute.is_some_and(|m| m >= from.max(480) && m < to.min(1_200))
    }

    /// Sends what is due to the borrower, only within the window of the day. A reminder whose
    /// amount has been paid is dropped.
    pub(crate) async fn send_reminders(&self, ctx: &mut Context) -> Result<(), Fault> {
        let terms = self.terms().await?;
        if !self.in_window(&terms) {
            return Ok(());
        }
        let today = self.today()?;
        let waiting = ctx
            .read_boxed(|rx| {
                let today = today.to_string();
                Box::pin(
                    async move { Ok::<_, Fault>(rx.all::<OpenReminders>((&today, PAGE)).await?) },
                )
            })
            .await?;
        for (loan, anchor, step) in waiting {
            let id = LoanId::parse(&loan).map_err(|_| Fault::Damaged)?;
            let held = self.loan(ctx, id).await?;
            let day = date(&anchor)?;
            let due = unpaid(&held, |pay| pay <= day)? > 0 || held.state == "overdue";
            let template = if step > 0 {
                "arrears"
            } else {
                "instalment_due"
            };
            if due {
                self.boundaries.step_boundary(Boundary::new(
                    "lending.Upkeep",
                    "reminder",
                    Moment::BeforeSending,
                ));
                let key = format!("{loan}:{anchor}:{step}");
                let reminders = &self.outside.reminders;
                if !reminders.remind(&key, held.borrower()?, template).await {
                    continue;
                }
            }
            self.boundaries.step_boundary(Boundary::new(
                "lending.Upkeep",
                "reminded",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(Cause::operation("lending.Reminder"), |tx| {
                let (loan, anchor) = (loan.clone(), anchor.clone());
                Box::pin(async move {
                    tx.run::<ReminderSent>((&loan, &anchor, step)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    async fn freeze(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.Party",
            "status",
            Moment::BeforeSending,
        ));
        let dead = self.outside.parties.deceased(party).await;
        if !dead.ok_or_else(Fault::down)? {
            return Ok(());
        }
        self.boundaries.step_boundary(Boundary::new(
            "lending.Party",
            "freeze",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Party"), |tx| {
            let party = party.to_string();
            Box::pin(async move {
                tx.optional::<LockBorrower>((&party,)).await?;
                tx.run::<FreezeLoans>((&party,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// On `party.statusChanged`: asks `parties`, and for a person who has died ends the
    /// permissions, stops interest, penalties and reminders and queues the loans for review.
    ///
    /// # Errors
    /// Where `parties` or the database does not answer; it is asked again later.
    pub async fn follow_party(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<(), Refusal<LendingError>> {
        self.freeze(ctx, party).await.map_err(refusal)
    }
}
