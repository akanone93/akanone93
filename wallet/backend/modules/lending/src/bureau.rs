// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Records to the credit bureau and their disputes (LND-130, LND-131).

use jiff::Span;
use kit_contract::{Admitted, Caller};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, LoanId, PartyId};

use crate::access::{Borrower, Wish};
use crate::fault::Fault;
use crate::loan::read_loan;
use crate::once::Once;
use crate::queries::{
    DecideRecord, InsertRecord, LateDisputes, PendingRecords, RecordAnswered, RecordDispute,
    ToReport,
};
use crate::{
    DecideDisputeRequest, DecideDisputeResponse, DisputeRecordRequest, DisputeRecordResponse,
    LendingError, LendingModule, op,
};

const PAGE: i64 = 100;
/// The consent without which nothing is sent where no law permits it.
const PURPOSE: &str = "bureau_request";

impl LendingModule {
    /// The month before the business date, as `YYYY-MM`.
    fn last_month(&self) -> Result<String, Fault> {
        let before = self.today()?.first_of_month();
        let before = before.checked_sub(Span::new().days(1));
        let before = before.map_err(|_| Fault::Damaged)?;
        Ok(format!("{:04}-{:02}", before.year(), before.month()))
    }

    /// Makes the records of last month that are missing, and sends those that wait.
    pub(crate) async fn report_records(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.make_records(ctx).await?;
        self.send_records(ctx).await?;
        let late = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<LateDisputes>((PAGE,)).await?) })
            })
            .await?;
        for (loan,) in late {
            self.outside.signals.raise("lending.disputeLate", &loan);
        }
        Ok(())
    }

    async fn make_records(&self, ctx: &mut Context) -> Result<(), Fault> {
        let by_law = self.terms().await?.bureau_by_law;
        let period = self.last_month()?;
        let today = self.today()?.to_string();
        let mut after = String::new();
        loop {
            let found = ctx
                .read_boxed(|rx| {
                    let (after, period) = (after.clone(), period.clone());
                    Box::pin(async move {
                        let params = (&*after, &*period, PAGE);
                        Ok::<_, Fault>(rx.all::<ToReport>(params).await?)
                    })
                })
                .await?;
            let Some((last, _)) = found.last() else {
                return Ok(());
            };
            after.clone_from(last);
            for (loan, borrower) in found {
                let party = PartyId::parse(&borrower).map_err(|_| Fault::Damaged)?;
                if !by_law {
                    self.boundaries.step_boundary(Boundary::new(
                        "lending.Bureau",
                        "consent",
                        Moment::BeforeSending,
                    ));
                    // No answer is never a yes.
                    if self.outside.consent.given(party, PURPOSE).await != Some(true) {
                        continue;
                    }
                }
                self.boundaries.step_boundary(Boundary::new(
                    "lending.Bureau",
                    "record",
                    Moment::BeforeStoring,
                ));
                ctx.transaction_boxed(Cause::operation("lending.Bureau"), |tx| {
                    let (loan, period, today) = (loan.clone(), period.clone(), today.clone());
                    Box::pin(async move {
                        tx.run::<InsertRecord>((&loan, &period, &today)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
        }
    }

    /// The loan, period and number are the key at the bureau: a repeat adds no second record.
    async fn send_records(&self, ctx: &mut Context) -> Result<(), Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { Ok::<_, Fault>(rx.all::<PendingRecords>(("", "", PAGE)).await?) },
                )
            })
            .await?;
        for (loan, period, number, borrower, content) in waiting {
            let id = LoanId::parse(&loan).map_err(|_| Fault::Damaged)?;
            let party = PartyId::parse(&borrower).map_err(|_| Fault::Damaged)?;
            let version = u32::try_from(number).map_err(|_| Fault::Damaged)?;
            self.boundaries.step_boundary(Boundary::new(
                "lending.Bureau",
                "submit",
                Moment::BeforeSending,
            ));
            let bureau = &self.outside.bureau;
            let answer = bureau.submit_record(id, party, &period, version, &content);
            let Some(taken) = answer.await else {
                continue;
            };
            if !taken {
                self.outside.signals.raise("lending.recordRejected", &loan);
            }
            self.boundaries.step_boundary(Boundary::new(
                "lending.Bureau",
                "answered",
                Moment::BeforeStoring,
            ));
            let state = if taken { "sent" } else { "rejected" };
            ctx.transaction_boxed(Cause::operation("lending.Bureau"), |tx| {
                let (loan, period) = (loan.clone(), period.clone());
                Box::pin(async move {
                    tx.run::<RecordAnswered>((&loan, &period, number, state))
                        .await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    pub(crate) async fn dispute(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DisputeRecord>,
        request: &DisputeRecordRequest,
    ) -> Result<DisputeRecordResponse, Fault> {
        let who = Borrower::of(admitted.principal())?;
        if admitted.principal().caller() != Caller::Customer || who.acting_for.is_some() {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        self.check_right(who, Wish::Change).await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let days = i32::from(self.terms().await?.correction_days);
        let id = request.loan_id.to_string();
        let loan = read_loan(tx, &id).await?;
        if loan.borrower != who.id().to_string() {
            return Err(Fault::not_found());
        }
        let (period, reason) = (request.period.as_str(), request.reason_code.as_str());
        let due = tx
            .optional::<RecordDispute>((&id, period, reason, days))
            .await?;
        let (due,) = due.ok_or(LendingError::RecordNotDisputable)?;
        let answer = DisputeRecordResponse {
            due_at: Instant::parse(&due).map_err(|_| Fault::Damaged)?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn decide_on_dispute(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DecideDispute>,
        request: &DecideDisputeRequest,
    ) -> Result<DecideDisputeResponse, Fault> {
        let signed = admitted.evidence().signed();
        let signed = signed.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let id = request.loan_id.to_string();
        let loan = read_loan(tx, &id).await?;
        self.not_own(signed.staff(), &loan).await?;
        let period = request.period.as_str();
        let state = if request.correct { "corrected" } else { "sent" };
        let staff = signed.staff().to_string();
        let params = (&*id, period, state, &*staff);
        if tx.run::<DecideRecord>(params).await? != 1 {
            return Err(LendingError::RecordNotDisputable.into());
        }
        if request.correct {
            let today = self.today()?.to_string();
            tx.run::<InsertRecord>((&id, period, &today)).await?;
        }
        let answer = DecideDisputeResponse {
            corrected: request.correct,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }
}
