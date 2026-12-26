// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.RequestHardship`, `DecideHardship` and `AcceptHardshipOption` (LND-090, LND-092):
//! one staff member proposes a new schedule, a second approves it, the customer accepts it.

use jiff::civil::Date;
use kit_contract::{Admitted, Code, Principal, UuidText};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_events::write;
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, StaffId};

use crate::access::{Borrower, Wish};
use crate::application::changed;
use crate::fault::Fault;
use crate::loan::{Loan, read_loan};
use crate::offer::{Line, date, lines};
use crate::once::Once;
use crate::product::Product;
use crate::queries::{
    AcceptHardship, ApproveHardship, InsertHardship, LapseHardship, LockBorrower, OpenHardship,
    ProposeHardship, ReadHardship, RefuseHardship, Reschedules,
};
use crate::schedule::{Method, Plan, schedule};
use crate::{
    AcceptHardshipOptionRequest, AcceptHardshipOptionResponse, DecideHardshipRequest,
    DecideHardshipResponse, LendingError, LendingEvent, LendingHardshipDecided,
    LendingHardshipRequested, LendingHardshipState, LendingHardshipStep, LendingModule,
    LendingRestructured, RequestHardshipRequest, RequestHardshipResponse, op,
};

/// The longest time to the first due date of a new schedule, in days.
const LATEST_FIRST_DUE: i32 = 90;

fn running(loan: &Loan) -> Result<(), Fault> {
    match loan.state.as_str() {
        "active" | "overdue" | "restructured" if !loan.frozen => Ok(()),
        "repaid" | "cancelled" | "written_off" => Err(LendingError::LoanClosed.into()),
        _ => Err(changed()),
    }
}

/// What the proposer asked for, checked against the loan as it stands.
#[derive(Clone)]
struct Asked {
    code: String,
    term: u16,
    first_due: Date,
}

/// The rows of the loan with a new plan for what is still owed. What is paid stays paid,
/// interest that fell due stays owed, and no charge arises that the old schedule did not have.
fn replaced(
    loan: &Loan,
    product: &Product,
    asked: &Asked,
    today: Date,
    business: impl Fn(Date) -> bool,
) -> Result<Vec<Line>, Fault> {
    let mut paid = loan.principal.saturating_sub(loan.outstanding);
    let (mut rows, mut left, mut charge, mut next) = (Vec::new(), 0_usize, 0_i64, None);
    for line in &loan.schedule {
        let due = date(&line.due)?;
        let covered = line.principal.min(paid);
        paid = paid.saturating_sub(covered);
        if due > today {
            left = left.saturating_add(1);
            charge = charge.saturating_add(line.interest);
            next.get_or_insert(due);
        }
        // A row to come keeps only what was paid ahead on it.
        if due <= today || covered > 0 {
            let interest = if due <= today { line.interest } else { 0 };
            let fees = if due <= today { line.fees } else { 0 };
            rows.push(Line {
                due: due.min(today).to_string(),
                pay: line.pay.clone().min(today.to_string()),
                principal: covered,
                interest,
                fees,
                ..line.clone()
            });
        }
    }
    let longer = usize::from(asked.term) > left;
    let later = next.is_none_or(|next| asked.first_due > next);
    let fits = match asked.code.as_str() {
        "pause" => later && usize::from(asked.term) >= left.max(1),
        "longer_term" | "lower_instalments" => longer,
        _ => false,
    };
    if !fits {
        return Err(Fault::invalid("term"));
    }
    let declining = product.plan(loan.principal, loan.term, today, asked.first_due);
    let mut plan: Plan = declining.ok_or(LendingError::ProductNotAvailable)?;
    plan.principal = loan.outstanding;
    plan.instalments = asked.term;
    if !matches!(plan.method, Method::Declining(_)) {
        plan.method = Method::Charge(charge);
    }
    (plan.payout_fee, plan.instalment_fee) = (0, 0);
    let made = schedule(&plan, business).map_err(|_| Fault::invalid("firstDueDate"))?;
    let start = u32::try_from(rows.len()).map_err(|_| Fault::Damaged)?;
    let new = lines(&made).into_iter().map(|mut line| {
        line.n = line.n.saturating_add(start);
        line
    });
    rows.extend(new);
    Ok(rows)
}

fn asked(request: &DecideHardshipRequest, today: Date) -> Result<Asked, Fault> {
    let code = request
        .option_code
        .as_ref()
        .ok_or(Fault::invalid("optionCode"))?;
    let term = request.term.and_then(|term| u16::try_from(term).ok());
    let term = term
        .filter(|term| *term > 0)
        .ok_or(Fault::invalid("term"))?;
    let first_due = match &request.first_due_date {
        Some(day) => date(&day.to_string())?,
        None => today
            .checked_add(jiff::Span::new().months(1))
            .map_err(|_| Fault::Damaged)?,
    };
    let days = today
        .until((jiff::Unit::Day, first_due))
        .map_err(|_| Fault::Damaged)?
        .get_days();
    if !(1..=LATEST_FIRST_DUE).contains(&days) {
        return Err(Fault::invalid("firstDueDate"));
    }
    Ok(Asked {
        code: code.as_str().to_owned(),
        term,
        first_due,
    })
}

async fn decided(tx: &mut Tx<'_>, loan: &Loan, result: &str) -> Result<(), Fault> {
    let event = LendingEvent::HardshipDecided(LendingHardshipDecided {
        loan_id: loan.id()?,
        party_id: loan.borrower()?,
        result_code: Code::parse(result).map_err(|_| Fault::Damaged)?,
    });
    write(tx, &loan.id, &event).await?;
    Ok(())
}

/// What one call of staff does, with all that it needs.
#[derive(Clone)]
struct Step {
    hardship: String,
    choice: LendingHardshipStep,
    option: Option<Asked>,
    product: Product,
    staff: [StaffId; 2],
    today: Date,
    answer_by: Date,
}

impl LendingModule {
    /// So many business days after a day.
    fn answer_by(&self, from: Date, days: u16) -> Result<Date, Fault> {
        let (mut day, mut left) = (from, days.clamp(1, 20));
        for _ in 0..90 {
            day = day.tomorrow().map_err(|_| Fault::Damaged)?;
            if self.outside.calendar.business(day) {
                left = left.saturating_sub(1);
                if left == 0 {
                    return Ok(day);
                }
            }
        }
        Err(Fault::Damaged)
    }

    pub(crate) async fn ask_help(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RequestHardship>,
        request: &RequestHardshipRequest,
    ) -> Result<RequestHardshipResponse, Fault> {
        let once = Once::of(admitted, request)?;
        let who = Borrower::of(admitted.principal())?;
        self.check_right(who, Wish::Change).await?;
        let id = request.loan_id.to_string();
        let loan = read_loan(tx, &id).await?;
        if who.id().to_string() != loan.borrower {
            return Err(Fault::not_found());
        }
        tx.optional::<LockBorrower>((&loan.borrower,)).await?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let terms = self.terms().await?;
        if terms.connected {
            return Err(LendingError::CapabilityMissing.into());
        }
        let loan = read_loan(tx, &id).await?;
        running(&loan)?;
        let today = self.today()?;
        tx.run::<LapseHardship>((&today.to_string(),)).await?;
        if tx.optional::<OpenHardship>((&id,)).await?.is_some() {
            return Err(LendingError::HardshipOpen.into());
        }
        let by = self
            .answer_by(today, terms.hardship_answer_days)?
            .to_string();
        let note = request.note_ref.as_ref().map(ToString::to_string);
        let params = (
            &*id,
            request.reason_code.as_str(),
            &*note.unwrap_or_default(),
            &*by,
        );
        let made = tx.optional::<InsertHardship>(params).await?;
        let (hardship,) = made.ok_or(Fault::Damaged)?;
        let event = LendingEvent::HardshipRequested(LendingHardshipRequested {
            loan_id: loan.id()?,
            party_id: loan.borrower()?,
        });
        write(tx, &id, &event).await?;
        let answer = RequestHardshipResponse {
            hardship_id: UuidText::parse(&hardship).map_err(|_| Fault::Damaged)?,
            answer_by: CalendarDate::parse(&by).map_err(|_| Fault::Damaged)?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// Writes one step of staff under the lock of the borrower.
    async fn staff_step(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        made: &Step,
    ) -> Result<LendingHardshipState, Fault> {
        tx.run::<LapseHardship>((&made.today.to_string(),)).await?;
        let loan = read_loan(tx, id).await?;
        running(&loan)?;
        let found = tx.optional::<ReadHardship>((&made.hardship, id)).await?;
        let (state, proposer, _) = found.ok_or_else(Fault::not_found)?;
        let [signer, _] = made.staff.map(|staff| staff.to_string());
        let by = made.answer_by.to_string();
        match (made.choice, state.as_str()) {
            (LendingHardshipStep::Propose, "requested") => {
                let option = made.option.as_ref().ok_or(Fault::invalid("optionCode"))?;
                let calendar = &self.outside.calendar;
                let business = |day| calendar.business(day);
                let rows = replaced(&loan, &made.product, option, made.today, business)?;
                let rows = serde_json::to_string(&rows).map_err(|_| Fault::Damaged)?;
                let made_before = tx.optional::<Reschedules>((id,)).await?;
                let (count,) = made_before.ok_or(Fault::Damaged)?;
                let version = i32::try_from(count.saturating_add(2)).map_err(|_| Fault::Damaged)?;
                let params = (
                    &*made.hardship,
                    &*option.code,
                    version,
                    loan.outstanding,
                    &*rows,
                    &*signer,
                    &*by,
                );
                tx.run::<ProposeHardship>(params).await?;
                Ok(LendingHardshipState::Proposed)
            }
            (LendingHardshipStep::Approve, "proposed") => {
                // The person who proposed does not approve.
                if proposer == signer {
                    return Err(LendingError::OwnOrRelatedCase.into());
                }
                let params = (&*made.hardship, &*signer, &*by);
                if tx.run::<ApproveHardship>(params).await? != 1 {
                    return Err(changed());
                }
                decided(tx, &loan, "proposed").await?;
                Ok(LendingHardshipState::Proposed)
            }
            (LendingHardshipStep::Refuse, "requested" | "proposed") => {
                tx.run::<RefuseHardship>((&made.hardship,)).await?;
                decided(tx, &loan, "refused").await?;
                Ok(LendingHardshipState::Refused)
            }
            _ => Err(changed()),
        }
    }

    pub(crate) async fn decide_help(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideHardship>,
        request: &DecideHardshipRequest,
        once: &Once,
    ) -> Result<DecideHardshipResponse, Fault> {
        let refused = || Fault::General(GeneralError::NotAllowed);
        let signed = admitted.evidence().signed().ok_or_else(refused)?;
        let second = signed.second().filter(|second| *second != signed.staff());
        let staff = [signed.staff(), second.ok_or_else(refused)?];
        let loan = self.loan(ctx, request.loan_id).await?;
        let (_, terms, product) = self.rate(&loan).await?;
        for person in staff {
            self.not_own(person, &loan).await?;
            self.boundaries.step_boundary(Boundary::new(
                "lending.DecideHardship",
                "limit",
                Moment::BeforeSending,
            ));
            let limit = self.outside.staff.limit(person).await;
            if limit.ok_or_else(Fault::down)? < loan.outstanding {
                return Err(LendingError::StaffLimit.into());
            }
        }
        let today = self.today()?;
        let option = match request.step {
            LendingHardshipStep::Propose => {
                let option = asked(request, today)?;
                // Never more instalments than the product allows at all.
                let most = product.instalments(product.term_max);
                if most.is_none_or(|(_, most)| option.term > most) {
                    return Err(Fault::invalid("term"));
                }
                Some(option)
            }
            _ => None,
        };
        let made = Step {
            hardship: request.hardship_id.to_string(),
            choice: request.step,
            option,
            product,
            staff,
            today,
            answer_by: self.answer_by(today, terms.hardship_answer_days)?,
        };
        self.boundaries.step_boundary(Boundary::new(
            "lending.DecideHardship",
            "record",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("lending.DecideHardship"), |tx| {
            let (module, made, once) = (self.clone(), made.clone(), once.clone());
            let (id, borrower) = (loan.id.clone(), loan.borrower.clone());
            Box::pin(async move {
                tx.optional::<LockBorrower>((&borrower,)).await?;
                if let Some(first) = once.first(tx).await? {
                    return Ok::<_, Fault>(first);
                }
                let state = module.staff_step(tx, &id, &made).await?;
                let answer = DecideHardshipResponse { state };
                once.keep(tx, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }

    /// The customer accepts exactly the version that two persons approved.
    pub(crate) async fn accept_help(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &AcceptHardshipOptionRequest,
        once: &Once,
    ) -> Result<AcceptHardshipOptionResponse, Fault> {
        let who = Borrower::of(principal)?;
        self.check_right(who, Wish::Change).await?;
        let loan = self.loan(ctx, request.loan_id).await?;
        if who.id().to_string() != loan.borrower {
            return Err(Fault::not_found());
        }
        let today = self.today()?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.AcceptHardshipOption",
            "accept",
            Moment::BeforeStoring,
        ));
        let (hardship, version) = (request.hardship_id.to_string(), request.schedule_version);
        ctx.transaction_boxed(Cause::operation("lending.AcceptHardshipOption"), |tx| {
            let (id, borrower) = (loan.id.clone(), loan.borrower.clone());
            let (hardship, once) = (hardship.clone(), once.clone());
            Box::pin(async move {
                tx.optional::<LockBorrower>((&borrower,)).await?;
                if let Some(first) = once.first(tx).await? {
                    return Ok::<_, Fault>(first);
                }
                tx.run::<LapseHardship>((&today.to_string(),)).await?;
                let loan = read_loan(tx, &id).await?;
                running(&loan)?;
                let wanted =
                    i32::try_from(version).map_err(|_| Fault::invalid("scheduleVersion"))?;
                let params = (&*hardship, &*id, wanted);
                if tx.run::<AcceptHardship>(params).await? != 1 {
                    return Err(LendingError::ConditionsChanged.into());
                }
                let event = LendingEvent::Restructured(LendingRestructured {
                    loan_id: loan.id()?,
                    party_id: loan.borrower()?,
                    schedule_version: version,
                });
                write(tx, &id, &event).await?;
                let answer = AcceptHardshipOptionResponse {
                    schedule_version: version,
                };
                once.keep(tx, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }

    /// Ends the requests whose time for an answer has passed (§3.3).
    pub(crate) async fn lapse_help(&self, ctx: &mut Context) -> Result<(), Fault> {
        let today = self.today()?.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "lending.Upkeep",
            "help",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.Lapse"), |tx| {
            let today = today.clone();
            Box::pin(async move {
                tx.run::<LapseHardship>((&today,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
