// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.WriteOff` and `lending.ConfirmFraud` (LND-093, LND-094). Two persons, neither of
//! them the borrower or related; the database does what follows from their signed row.

use kit_contract::{Admitted, Code, Declared};
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_events::write;
use kit_flow::{Boundary, Moment};
use kit_ids::StaffId;
use kit_money::Money;

use crate::application::changed;
use crate::fault::Fault;
use crate::loan::{Loan, read_loan};
use crate::once::Once;
use crate::queries::{InsertFraud, InsertWriteoff, LockBorrower};
use crate::{
    ConfirmFraudRequest, ConfirmFraudResponse, LendingCancelled, LendingError, LendingEvent,
    LendingLoan, LendingModule, LendingWrittenOff, WriteOffRequest, WriteOffResponse, op,
};

/// What the two persons sign.
#[derive(Clone)]
struct Signed {
    loan: String,
    /// The amount of a write-off; none for fraud.
    amount: Option<Money>,
    reason: String,
    etag: Option<String>,
    staff: [StaffId; 2],
}

/// Two different persons, or nothing is done.
fn both<O: Declared>(admitted: &Admitted<O>) -> Result<[StaffId; 2], Fault> {
    let refused = || Fault::General(GeneralError::NotAllowed);
    let signed = admitted.evidence().signed().ok_or_else(refused)?;
    let second = signed.second().filter(|second| *second != signed.staff());
    Ok([signed.staff(), second.ok_or_else(refused)?])
}

fn claim(loan: &Loan) -> i64 {
    loan.outstanding
        .saturating_add(loan.interest_due)
        .saturating_add(loan.penalty_due)
        .saturating_add(loan.costs_due)
}

impl LendingModule {
    async fn signed(
        &self,
        ctx: &mut Context,
        made: &Signed,
        once: &Once,
    ) -> Result<LendingLoan, Fault> {
        let id = kit_ids::LoanId::parse(&made.loan).map_err(|_| Fault::Damaged)?;
        let loan = self.loan(ctx, id).await?;
        for staff in made.staff {
            self.not_own(staff, &loan).await?;
            if let Some(amount) = made.amount {
                self.boundaries.step_boundary(Boundary::new(
                    "lending.Staff",
                    "limit",
                    Moment::BeforeSending,
                ));
                let limit = self.outside.staff.limit(staff).await;
                if limit.ok_or_else(Fault::down)? < amount.minor_units() {
                    return Err(LendingError::StaffLimit.into());
                }
            }
        }
        self.boundaries
            .step_boundary(Boundary::new("lending.Staff", "sign", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("lending.Signed"), |tx| {
            let (made, once) = (made.clone(), once.clone());
            let borrower = loan.borrower.clone();
            Box::pin(async move {
                tx.optional::<LockBorrower>((&borrower,)).await?;
                if let Some(first) = once.first::<WriteOffResponse>(tx).await? {
                    return Ok::<_, Fault>(first.loan);
                }
                let loan = read_loan(tx, &made.loan).await?;
                let version = loan.version.to_string();
                if made.etag.as_ref().is_some_and(|etag| *etag != version) {
                    return Err(changed());
                }
                let [first, second] = made.staff.map(|staff| staff.to_string());
                let running = matches!(loan.state.as_str(), "active" | "overdue" | "restructured");
                if let Some(amount) = made.amount {
                    if !running {
                        return Err(changed());
                    }
                    // To the smallest unit: not less, not more.
                    let code = amount.currency().code();
                    if code != loan.currency || amount.minor_units() != claim(&loan) {
                        return Err(Fault::invalid("amount"));
                    }
                    let params = (&*made.loan, claim(&loan), &*made.reason, &*first, &*second);
                    tx.run::<InsertWriteoff>(params).await?;
                    let event = LendingEvent::WrittenOff(LendingWrittenOff {
                        loan_id: loan.id()?,
                        party_id: loan.borrower()?,
                        amount,
                    });
                    write(tx, &made.loan, &event).await?;
                } else {
                    if !running && loan.state != "written_off" {
                        return Err(changed());
                    }
                    let params = (&*made.loan, &*made.reason, &*first, &*second);
                    tx.run::<InsertFraud>(params).await?;
                    let event = LendingEvent::Cancelled(LendingCancelled {
                        loan_id: loan.id()?,
                        party_id: loan.borrower()?,
                        reason_code: Code::parse("fraud").map_err(|_| Fault::Damaged)?,
                    });
                    write(tx, &made.loan, &event).await?;
                }
                let answer = WriteOffResponse {
                    loan: read_loan(tx, &made.loan).await?.shown()?,
                };
                once.keep(tx, &answer).await?;
                Ok(answer.loan)
            })
        })
        .await
    }

    pub(crate) async fn write_off_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::WriteOff>,
        request: &WriteOffRequest,
        once: &Once,
    ) -> Result<WriteOffResponse, Fault> {
        let made = Signed {
            loan: request.loan_id.to_string(),
            amount: Some(request.amount),
            reason: request.reason_code.as_str().to_owned(),
            etag: request.etag.as_ref().map(|e| e.as_str().to_owned()),
            staff: both(admitted)?,
        };
        let loan = self.signed(ctx, &made, once).await?;
        Ok(WriteOffResponse { loan })
    }

    pub(crate) async fn confirm_fraud_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ConfirmFraud>,
        request: &ConfirmFraudRequest,
        once: &Once,
    ) -> Result<ConfirmFraudResponse, Fault> {
        let made = Signed {
            loan: request.loan_id.to_string(),
            amount: None,
            reason: request.reason_code.as_str().to_owned(),
            etag: request.etag.as_ref().map(|e| e.as_str().to_owned()),
            staff: both(admitted)?,
        };
        let loan = self.signed(ctx, &made, once).await?;
        Ok(ConfirmFraudResponse { loan })
    }
}
