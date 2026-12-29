// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A loan that a lender keeps: its one creation (LND-152), the copy that is shown (LND-151) and
//! what may be paid on it.

use jiff::civil::Date;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;
use serde::Deserialize;

use crate::accrual::{Owed, Part, allocate};
use crate::fault::Fault;
use crate::loan::Loan;
use crate::modes::Capability;
use crate::offer::Line;
use crate::payout::{End, finish};
use crate::ports::{Copy, Creation, Instalment, Made};
use crate::queries::{AnswerCreation, KeepCopy, OutdateCopy, ReadCreation, SendCreation};
use crate::{LendingError, LendingModule};

/// The most instalments that a schedule can have.
const LINES: usize = 1_000;

#[derive(Clone, Deserialize)]
pub(crate) struct Kept {
    sent: bool,
    state: String,
    approval: Option<String>,
    approved_at: i64,
    contract_hash: String,
    pub(crate) reference: Option<String>,
    pub(crate) lines: Option<Vec<Line>>,
    copy: Option<Copy>,
    as_of: Option<i64>,
    read_at: Option<i64>,
}

/// A loan as it is shown.
pub(crate) struct Shown {
    pub(crate) loan: Loan,
    pub(crate) as_of: Instant,
    /// The lender did not answer: this is its last copy.
    pub(crate) outdated: bool,
    copy: Option<Copy>,
}

/// The schedule of the lender as it is stored here; nothing where it is none for the amount.
fn lines(amount: i64, given: &[Instalment]) -> Option<Vec<Line>> {
    let (mut left, mut before) = (amount, None);
    let mut lines = Vec::new();
    for one in given {
        let parts = [one.principal, one.interest, one.fees, one.penalty, one.paid];
        if parts.iter().any(|part| *part < 0) || before.is_some_and(|before| before >= one.due_on) {
            return None;
        }
        before = Some(one.due_on);
        left = left.checked_sub(one.principal).filter(|left| *left >= 0)?;
        lines.push(Line {
            n: u32::try_from(lines.len()).ok()?.checked_add(1)?,
            due: one.due_on.to_string(),
            pay: one.due_on.to_string(),
            principal: one.principal,
            interest: one.interest,
            fees: one.fees,
            outstanding: left,
            capped: false,
        });
    }
    (left == 0 && !lines.is_empty() && lines.len() <= LINES).then_some(lines)
}

/// Whether the loan that the lender made is the one of the contract, and costs no more.
fn as_signed(loan: &Loan, reference: &str, given: &[Instalment]) -> Option<Vec<Line>> {
    let made = lines(loan.principal, given)?;
    let first = made.iter().try_fold(0_i64, |sum, line| {
        sum.checked_add(line.principal)?
            .checked_add(line.interest)?
            .checked_add(line.fees)
    })?;
    let known =
        (1..=64).contains(&reference.len()) && reference.bytes().all(|b| b.is_ascii_graphic());
    let fresh = given.iter().all(|one| one.paid == 0 && one.penalty == 0);
    let cost = first.checked_sub(loan.paid_out)?;
    (known && fresh && cost <= loan.total_cost).then_some(made)
}

/// Whether a copy can be a copy of this loan.
fn sound(loan: &Loan, copy: &Copy, now: i64) -> bool {
    let amounts = [
        copy.interest_due,
        copy.penalty_due,
        copy.settlement.unwrap_or(0),
    ];
    copy.currency == loan.currency
        && amounts.iter().all(|amount| *amount >= 0)
        && (0..=loan.principal).contains(&copy.principal_left)
        && state(&copy.state).is_some()
        && lines(loan.principal, &copy.instalments).is_some()
        && copy.as_of <= now.saturating_add(60_000)
}

fn state(word: &str) -> Option<&'static str> {
    Some(match word {
        "created" | "active" => "active",
        "overdue" => "overdue",
        "repaid" => "repaid",
        "written_off" => "written_off",
        "cancelled" => "cancelled",
        _ => return None,
    })
}

/// The loan with what its lender says of it.
fn over(mut loan: Loan, copy: &Copy) -> Result<Loan, Fault> {
    state(&copy.state)
        .ok_or(Fault::Damaged)?
        .clone_into(&mut loan.state);
    loan.outstanding = copy.principal_left;
    loan.interest_due = copy.interest_due;
    loan.penalty_due = copy.penalty_due;
    loan.costs_due = 0;
    loan.days_late = copy.days_late;
    loan.schedule = lines(loan.principal, &copy.instalments).ok_or(Fault::Damaged)?;
    Ok(loan)
}

impl Shown {
    /// What is due by today and what ends the loan, from an answer of now.
    pub(crate) fn positions(&self, today: Date) -> Result<(Owed, Option<Owed>), Fault> {
        const ORDER: [Part; 4] = [Part::Penalty, Part::Costs, Part::Interest, Part::Principal];
        let copy = self.copy.as_ref().filter(|_| !self.outdated);
        let copy = copy.ok_or(LendingError::ProviderUnavailable)?;
        let mut due = Owed::default();
        for one in copy.instalments.iter().filter(|one| one.due_on <= today) {
            let owed = Owed {
                costs: one.fees,
                penalty: one.penalty,
                interest: one.interest,
                principal: one.principal,
            };
            let (paid, _) = allocate(one.paid, &owed, &ORDER);
            due.costs = due
                .costs
                .saturating_add(owed.costs.saturating_sub(paid.costs));
            due.penalty = due
                .penalty
                .saturating_add(owed.penalty.saturating_sub(paid.penalty));
            due.interest = due
                .interest
                .saturating_add(owed.interest.saturating_sub(paid.interest));
            due.principal = due
                .principal
                .saturating_add(owed.principal.saturating_sub(paid.principal));
        }
        let settle = match copy.settlement {
            None => None,
            Some(all) => {
                let rest = all.saturating_sub(copy.principal_left);
                let interest = rest.saturating_sub(copy.penalty_due);
                if interest < 0 {
                    return Err(LendingError::ProviderUnavailable.into());
                }
                Some(Owed {
                    costs: 0,
                    penalty: copy.penalty_due,
                    interest,
                    principal: copy.principal_left,
                })
            }
        };
        Ok((due, settle))
    }
}

/// Whether the lender offers it (LND-001).
pub(crate) fn able(terms: &crate::product::Terms, wanted: Capability) -> Result<(), Fault> {
    if terms.capabilities.contains(&wanted) {
        return Ok(());
    }
    Err(LendingError::CapabilityMissing.into())
}

impl LendingModule {
    pub(crate) async fn kept(&self, ctx: &mut Context, loan: &str) -> Result<Option<Kept>, Fault> {
        let found = ctx
            .read_boxed(|rx| {
                let loan = loan.to_owned();
                Box::pin(
                    async move { Ok::<_, Fault>(rx.optional::<ReadCreation>((&loan,)).await?) },
                )
            })
            .await?;
        found
            .map(|(text,)| serde_json::from_str(&text).map_err(|_| Fault::Damaged))
            .transpose()
    }

    /// Records that the creation is about to be sent; whether this call is the one to send it.
    async fn claim_creation(&self, ctx: &mut Context, loan: &Loan) -> Result<bool, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.Creation",
            "send",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Creation"), |tx| {
            let id = loan.id.clone();
            Box::pin(async move { Ok(tx.run::<SendCreation>((&id,)).await? == 1) })
        })
        .await
    }

    /// Sends the creation once, and only asks about it ever after.
    async fn ask_creation(
        &self,
        ctx: &mut Context,
        loan: &Loan,
        kept: &Kept,
    ) -> Result<Option<Made>, Fault> {
        let lender = &self.outside.lender;
        if kept.sent || !self.claim_creation(ctx, loan).await? {
            self.boundaries.step_boundary(Boundary::new(
                "lending.Creation",
                "enquire",
                Moment::BeforeSending,
            ));
            return Ok(lender.made(loan.id()?).await);
        }
        let terms = self.terms().await?;
        let product = terms.version(&loan.product_code, loan.product_version);
        let ask = Creation {
            loan: loan.id()?,
            borrower: loan.borrower()?,
            product: loan.product_code.clone(),
            version: loan.product_version,
            amount: loan.money(loan.principal)?,
            term: loan.term,
            rhythm: product.ok_or(LendingError::ProductNotAvailable)?.rhythm,
            contract_hash: kept.contract_hash.clone(),
            approval: kept.approval.clone(),
            approved_at: Instant::from_unix_millis(kept.approved_at).map_err(|_| Fault::Damaged)?,
        };
        self.boundaries.step_boundary(Boundary::new(
            "lending.Creation",
            "create",
            Moment::BeforeSending,
        ));
        // That it never had it is proven only by a later enquiry.
        let made = lender.create(ask).await;
        Ok(made.filter(|made| *made != Made::NeverReceived))
    }

    /// The schedule of the loan at the lender; nothing while it is not clear that it has made
    /// the loan, or where it has declined, which ends the loan here (LND-152).
    pub(crate) async fn created(
        &self,
        ctx: &mut Context,
        loan: &Loan,
        kept: Kept,
    ) -> Result<Option<Kept>, Fault> {
        if kept.state == "created" {
            return Ok(Some(kept));
        }
        let Some(made) = self.ask_creation(ctx, loan, &kept).await? else {
            return Ok(None);
        };
        let (state, reference, made) = match made {
            Made::Pending => return Ok(None),
            Made::Refused => ("refused", String::new(), None),
            Made::NeverReceived => ("never_received", String::new(), None),
            Made::Created {
                reference,
                instalments,
            } => {
                let Some(lines) = as_signed(loan, &reference, &instalments) else {
                    // Another loan than the signed one is not paid out; a person has to look.
                    let signals = &self.outside.signals;
                    signals.raise("lending.lenderTermsDiffer", &loan.id);
                    return Ok(None);
                };
                ("created", reference, Some(lines))
            }
        };
        let text = made.as_ref().map(serde_json::to_string).transpose();
        let text = text.map_err(|_| Fault::Damaged)?.unwrap_or_default();
        self.boundaries.step_boundary(Boundary::new(
            "lending.Creation",
            "answer",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Creation"), |tx| {
            let (id, reference, text) = (loan.id.clone(), reference.clone(), text.clone());
            Box::pin(async move {
                let answered = (&*id, state, &*reference, &*text);
                if tx.run::<AnswerCreation>(answered).await? == 1 && state != "created" {
                    finish(tx, &id, &End::Failed(state)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let kept = self.kept(ctx, &loan.id).await?;
        Ok(kept.filter(|kept| kept.state == "created"))
    }

    /// The loan with the copy of its lender: a young one, a new one, or the last one marked as
    /// outdated. `ask` is false where the lender has just not answered.
    pub(crate) async fn copied(
        &self,
        ctx: &mut Context,
        loan: Loan,
        seconds: u32,
        ask: bool,
    ) -> Result<Shown, Fault> {
        let now = self.outside.clock.now();
        // What is not paid out yet, or never was, is known here.
        if matches!(loan.state.as_str(), "accepted" | "disbursing" | "cancelled") {
            return Ok(Shown {
                loan,
                as_of: now,
                outdated: false,
                copy: None,
            });
        }
        let kept = self.kept(ctx, &loan.id).await?;
        let kept = kept.ok_or(LendingError::ProviderUnavailable)?;
        let reference = kept.reference.as_deref();
        let reference = reference.ok_or(LendingError::ProviderUnavailable)?;
        let age = i64::from(seconds).saturating_mul(1000);
        let young = kept
            .read_at
            .is_some_and(|read| now.unix_millis().saturating_sub(read) < age);
        let (mut copy, mut as_of) = (kept.copy, kept.as_of);
        if !young {
            self.boundaries.step_boundary(Boundary::new(
                "lending.Copy",
                "ask",
                Moment::BeforeSending,
            ));
            let new = if ask {
                self.outside.lender.copy(reference, self.today()?).await
            } else {
                None
            };
            // An answer from before the kept one is as good as none.
            let new = new.filter(|new| {
                sound(&loan, new, now.unix_millis()) && as_of.is_none_or(|kept| kept <= new.as_of)
            });
            let Some(new) = new else {
                let copy = copy.ok_or(LendingError::ProviderUnavailable)?;
                return shown(loan, copy, as_of, true);
            };
            self.keep_copy(ctx, &loan.id, &new, now).await?;
            (as_of, copy) = (Some(new.as_of), Some(new));
        }
        shown(loan, copy.ok_or(Fault::Damaged)?, as_of, false)
    }

    async fn keep_copy(
        &self,
        ctx: &mut Context,
        id: &str,
        copy: &Copy,
        now: Instant,
    ) -> Result<(), Fault> {
        let text = serde_json::to_string(copy).map_err(|_| Fault::Damaged)?;
        self.boundaries
            .step_boundary(Boundary::new("lending.Copy", "keep", Moment::BeforeStoring));
        ctx.transaction_boxed(Cause::operation("lending.Copy"), |tx| {
            let (id, text) = (id.to_owned(), text.clone());
            let times = (copy.as_of, now.unix_millis());
            Box::pin(async move {
                tx.run::<KeepCopy>((&id, &text, times.0, times.1)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The next reading asks the lender: a payment has changed the loan.
    pub(crate) async fn outdate(&self, ctx: &mut Context, loan: &str) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.Copy",
            "outdate",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Copy"), |tx| {
            let loan = loan.to_owned();
            Box::pin(async move {
                tx.run::<OutdateCopy>((&loan,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

fn shown(loan: Loan, copy: Copy, as_of: Option<i64>, outdated: bool) -> Result<Shown, Fault> {
    let as_of = as_of.ok_or(Fault::Damaged)?;
    Ok(Shown {
        loan: over(loan, &copy)?,
        as_of: Instant::from_unix_millis(as_of).map_err(|_| Fault::Damaged)?,
        outdated,
        copy: Some(copy),
    })
}
