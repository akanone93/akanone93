// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`: its line leaves
//! the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use std::sync::Arc;

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_flow::Boundaries;
use kit_ids::Clock;

use crate::fault::refusal;
use crate::ports::{Catalogue, Parties, Stores};
use crate::{
    AcceptHardshipOptionRequest, AcceptHardshipOptionResponse, AcceptOfferRequest,
    AcceptOfferResponse, AnswerGuaranteeRequest, AnswerGuaranteeResponse, CancelLoanRequest,
    CancelLoanResponse, CheckCoverRequest, CheckCoverResponse, CheckEligibilityRequest,
    CheckEligibilityResponse, ConfirmFraudRequest, ConfirmFraudResponse, DecideApplicationRequest,
    DecideApplicationResponse, DecideDisputeRequest, DecideDisputeResponse, DecideHardshipRequest,
    DecideHardshipResponse, DisputeRecordRequest, DisputeRecordResponse, GetAllowanceRequest,
    GetAllowanceResponse, GetApplicationRequest, GetApplicationResponse, GetLoanRequest,
    GetLoanResponse, InviteGuarantorRequest, InviteGuarantorResponse, LendingApi, LendingError,
    ListApplicationsRequest, ListApplicationsResponse, ListLoansRequest, ListLoansResponse,
    ListProductsRequest, ListProductsResponse, OpenOfferRequest, OpenOfferResponse,
    PrepareRepaymentRequest, PrepareRepaymentResponse, RecordContactRequest, RecordContactResponse,
    ReleaseAllowanceRequest, ReleaseAllowanceResponse, RequestHardshipRequest,
    RequestHardshipResponse, RequestReviewRequest, RequestReviewResponse, RunDayEndRequest,
    RunDayEndResponse, SaveStepRequest, SaveStepResponse, SetAutoRepaymentRequest,
    SetAutoRepaymentResponse, StartApplicationRequest, StartApplicationResponse,
    StopPenaltyRequest, StopPenaltyResponse, SubmitApplicationRequest, SubmitApplicationResponse,
    WithdrawApplicationRequest, WithdrawApplicationResponse, WriteOffRequest, WriteOffResponse, op,
};

/// What the module reaches outside its database.
pub struct Parts {
    /// Products and settings.
    pub catalogue: Arc<dyn Catalogue>,
    /// Parties and their rights.
    pub parties: Arc<dyn Parties>,
    /// The app stores of devices.
    pub stores: Arc<dyn Stores>,
    /// The time.
    pub clock: Arc<dyn Clock>,
}

/// The module over its database.
#[derive(Clone)]
pub struct LendingModule {
    pub(crate) outside: Arc<Parts>,
    pub(crate) boundaries: Boundaries,
}

impl LendingModule {
    /// The module with what it reaches.
    #[must_use]
    pub fn new(parts: Parts) -> Self {
        Self {
            outside: Arc::new(parts),
            boundaries: Boundaries::default(),
        }
    }

    /// The same, telling a test of each step boundary.
    pub fn watched_by(&mut self, boundaries: Boundaries) {
        self.boundaries = boundaries;
    }
}

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<LendingError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<LendingError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<LendingError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ({$($built:item)*} $($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl LendingApi for LendingModule {
            type Store = DbStore;

            $($built)*
            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    {
        async fn list_products(
            &self,
            _: &mut Context,
            admitted: &Admitted<op::ListProducts>,
            _: ListProductsRequest,
        ) -> Result<ListProductsResponse, Refusal<LendingError>> {
            let now = self.outside.clock.now();
            self.products_for(admitted.principal(), now).await.map_err(refusal)
        }

        async fn check_eligibility(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::CheckEligibility>,
            request: CheckEligibilityRequest,
        ) -> Result<CheckEligibilityResponse, Refusal<LendingError>> {
            let found = self.eligibility(ctx, admitted.principal(), &request).await;
            found.map_err(refusal)
        }
    }
    reads check_cover(op::CheckCover, CheckCoverRequest) -> CheckCoverResponse;
    acts start_application(op::StartApplication, StartApplicationRequest) -> StartApplicationResponse;
    acts save_step(op::SaveStep, SaveStepRequest) -> SaveStepResponse;
    acts submit_application(op::SubmitApplication, SubmitApplicationRequest) -> SubmitApplicationResponse;
    acts withdraw_application(op::WithdrawApplication, WithdrawApplicationRequest) -> WithdrawApplicationResponse;
    reads get_application(op::GetApplication, GetApplicationRequest) -> GetApplicationResponse;
    reads list_applications(op::ListApplications, ListApplicationsRequest) -> ListApplicationsResponse;
    writes open_offer(op::OpenOffer, OpenOfferRequest) -> OpenOfferResponse;
    acts accept_offer(op::AcceptOffer, AcceptOfferRequest) -> AcceptOfferResponse;
    writes request_review(op::RequestReview, RequestReviewRequest) -> RequestReviewResponse;
    writes invite_guarantor(op::InviteGuarantor, InviteGuarantorRequest) -> InviteGuarantorResponse;
    acts answer_guarantee(op::AnswerGuarantee, AnswerGuaranteeRequest) -> AnswerGuaranteeResponse;
    reads list_loans(op::ListLoans, ListLoansRequest) -> ListLoansResponse;
    reads get_loan(op::GetLoan, GetLoanRequest) -> GetLoanResponse;
    reads prepare_repayment(op::PrepareRepayment, PrepareRepaymentRequest) -> PrepareRepaymentResponse;
    acts set_auto_repayment(op::SetAutoRepayment, SetAutoRepaymentRequest) -> SetAutoRepaymentResponse;
    acts cancel_loan(op::CancelLoan, CancelLoanRequest) -> CancelLoanResponse;
    writes request_hardship(op::RequestHardship, RequestHardshipRequest) -> RequestHardshipResponse;
    acts accept_hardship_option(op::AcceptHardshipOption, AcceptHardshipOptionRequest) -> AcceptHardshipOptionResponse;
    writes dispute_record(op::DisputeRecord, DisputeRecordRequest) -> DisputeRecordResponse;
    acts decide_application(op::DecideApplication, DecideApplicationRequest) -> DecideApplicationResponse;
    acts decide_hardship(op::DecideHardship, DecideHardshipRequest) -> DecideHardshipResponse;
    writes stop_penalty(op::StopPenalty, StopPenaltyRequest) -> StopPenaltyResponse;
    writes record_contact(op::RecordContact, RecordContactRequest) -> RecordContactResponse;
    acts write_off(op::WriteOff, WriteOffRequest) -> WriteOffResponse;
    acts confirm_fraud(op::ConfirmFraud, ConfirmFraudRequest) -> ConfirmFraudResponse;
    writes decide_dispute(op::DecideDispute, DecideDisputeRequest) -> DecideDisputeResponse;
    reads get_allowance(op::GetAllowance, GetAllowanceRequest) -> GetAllowanceResponse;
    acts release_allowance(op::ReleaseAllowance, ReleaseAllowanceRequest) -> ReleaseAllowanceResponse;
    acts run_day_end(op::RunDayEnd, RunDayEndRequest) -> RunDayEndResponse;
}
