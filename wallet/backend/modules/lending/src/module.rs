// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`: its line leaves
//! the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;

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

/// The module over its database.
#[derive(Debug, Default, Clone, Copy)]
pub struct LendingModule;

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
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl LendingApi for LendingModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    reads list_products(op::ListProducts, ListProductsRequest) -> ListProductsResponse;
    reads check_eligibility(op::CheckEligibility, CheckEligibilityRequest) -> CheckEligibilityResponse;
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
