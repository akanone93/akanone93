// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Work of staff on arrears: `lending.StopPenalty` and `lending.RecordContact` (LND-085,
//! LND-086), and a loan as an answer shows it.

use kit_contract::{Admitted, Code, PersonalText, UuidText};
use kit_db::Tx;
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, StaffId};

use crate::application::changed;
use crate::fault::Fault;
use crate::loan::{Loan, read_loan};
use crate::once::Once;
use crate::queries::{InsertContact, LockBorrower, StopPenaltyOf};
use crate::{
    LendingError, LendingLoan, LendingLoanState, LendingModule, RecordContactRequest,
    RecordContactResponse, StopPenaltyRequest, StopPenaltyResponse, op,
};

impl Loan {
    pub(crate) fn shown(&self) -> Result<LendingLoan, Fault> {
        let state = match self.state.as_str() {
            "accepted" => LendingLoanState::Accepted,
            "disbursing" => LendingLoanState::Disbursing,
            "active" => LendingLoanState::Active,
            "overdue" => LendingLoanState::Overdue,
            "restructured" => LendingLoanState::Restructured,
            "repaid" => LendingLoanState::Repaid,
            "written_off" => LendingLoanState::WrittenOff,
            "cancelled" => LendingLoanState::Cancelled,
            _ => return Err(Fault::Damaged),
        };
        let code = |text: &str| Code::parse(text).map_err(|_| Fault::Damaged);
        Ok(LendingLoan {
            id: self.id()?,
            product_code: code(&self.product_code)?,
            product_version: self.product_version,
            state,
            principal: self.money(self.principal)?,
            outstanding: self.money(self.outstanding)?,
            interest_due: self.money(self.interest_due)?,
            penalty_due: self.money(self.penalty_due)?,
            costs_due: self.money(self.costs_due)?,
            days_late: self.days_late,
            etag: code(&self.version.to_string())?,
        })
    }
}

impl LendingModule {
    /// The number for a contact about arrears, only within the window of the day and only
    /// while the loan is in arrears (LND-085).
    async fn number_to_call(&self, loan: &Loan) -> Result<Option<PersonalText>, Fault> {
        let arrears = matches!(loan.state.as_str(), "overdue" | "written_off") && !loan.frozen;
        if !arrears || !self.in_window(&*self.terms().await?) {
            return Ok(None);
        }
        self.boundaries.step_boundary(Boundary::new(
            "lending.RecordContact",
            "telephone",
            Moment::BeforeSending,
        ));
        let number = self.outside.parties.telephone(loan.borrower()?).await;
        Ok(number.map(PersonalText::new))
    }

    /// Staff do nothing on their own loan or that of a related person.
    pub(crate) async fn not_own(&self, staff: StaffId, loan: &Loan) -> Result<(), Fault> {
        for party in [&loan.borrower, &loan.party_id] {
            let party = PartyId::parse(party).map_err(|_| Fault::Damaged)?;
            self.boundaries.step_boundary(Boundary::new(
                "lending.Staff",
                "related",
                Moment::BeforeSending,
            ));
            match self.outside.staff.related(staff, party).await {
                Some(false) => {}
                Some(true) => return Err(LendingError::OwnOrRelatedCase.into()),
                None => return Err(Fault::down()),
            }
        }
        Ok(())
    }

    pub(crate) async fn stop(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StopPenalty>,
        request: &StopPenaltyRequest,
    ) -> Result<StopPenaltyResponse, Fault> {
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let signed = admitted.evidence().signed();
        let signed = signed.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let id = request.loan_id.to_string();
        let loan = read_loan(tx, &id).await?;
        self.not_own(signed.staff(), &loan).await?;
        tx.optional::<LockBorrower>((&loan.borrower,)).await?;
        let loan = read_loan(tx, &id).await?;
        if matches!(loan.state.as_str(), "repaid" | "cancelled") {
            return Err(LendingError::LoanClosed.into());
        }
        let version = loan.version.to_string();
        if request.etag.as_ref().is_some_and(|e| e.as_str() != version) {
            return Err(changed());
        }
        tx.run::<StopPenaltyOf>((&id,)).await?;
        let answer = StopPenaltyResponse {
            loan: read_loan(tx, &id).await?.shown()?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// A contact with the borrower about arrears. There is no kind for a third person.
    pub(crate) async fn contact(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RecordContact>,
        request: &RecordContactRequest,
    ) -> Result<RecordContactResponse, Fault> {
        let once = Once::of(admitted, request)?;
        if let Some(mut first) = once.first::<RecordContactResponse>(tx).await? {
            let loan = read_loan(tx, &request.loan_id.to_string()).await?;
            first.telephone_number = self.number_to_call(&loan).await?;
            return Ok(first);
        }
        let signed = admitted.evidence().signed();
        let signed = signed.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let kind = request.kind_code.as_str();
        if !["call", "visit", "message"].contains(&kind) {
            return Err(Fault::invalid("kindCode"));
        }
        let outcome = request.outcome_code.as_str();
        let outcomes = ["reached", "silent", "promised", "declined", "unreachable"];
        if !outcomes.contains(&outcome) {
            return Err(Fault::invalid("outcomeCode"));
        }
        let id = request.loan_id.to_string();
        let loan = read_loan(tx, &id).await?;
        self.not_own(signed.staff(), &loan).await?;
        // Only about arrears, and not once the borrower has died.
        if !matches!(loan.state.as_str(), "overdue" | "written_off") || loan.frozen {
            return Err(changed());
        }
        let row = serde_json::json!({
            "loan_id": id, "staff": signed.staff().to_string(), "kind": kind,
            "outcome": outcome, "note_ref": request.note_ref.as_ref().map(ToString::to_string),
            "reason": request.reason_code.as_str(),
        });
        let made = tx.optional::<InsertContact>((&row.to_string(),)).await?;
        let (contact,) = made.ok_or(Fault::Damaged)?;
        let mut answer = RecordContactResponse {
            contact_id: UuidText::parse(&contact).map_err(|_| Fault::Damaged)?,
            telephone_number: None,
        };
        // The number is never kept with the answer.
        once.keep(tx, &answer).await?;
        answer.telephone_number = self.number_to_call(&loan).await?;
        Ok(answer)
    }
}
