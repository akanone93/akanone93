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
use kit_ids::{Clock, Random};

use crate::fault::{halt, refusal};
use crate::ports::{
    Assess, Bureau, Calendar, Catalogue, Consent, Documents, History, Lender, Movements, Notices,
    Parties, Reminders, Risk, Signals, Staff, Stores,
};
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
    /// Consents.
    pub consent: Arc<dyn Consent>,
    /// The risk decision.
    pub risk: Arc<dyn Risk>,
    /// The credit bureau.
    pub bureau: Arc<dyn Bureau>,
    /// Movements of a party.
    pub history: Arc<dyn History>,
    /// Messages.
    pub notices: Arc<dyn Notices>,
    /// Reminders and messages of arrears.
    pub reminders: Arc<dyn Reminders>,
    /// What a decision is made of.
    pub assess: Arc<dyn Assess>,
    /// The lender of the `connected` mode.
    pub lender: Arc<dyn Lender>,
    /// What a person has to look at.
    pub signals: Arc<dyn Signals>,
    /// The staff.
    pub staff: Arc<dyn Staff>,
    /// Fact sheets and contracts.
    pub documents: Arc<dyn Documents>,
    /// `movement`, which moves the money.
    pub movements: Arc<dyn Movements>,
    /// Business days.
    pub calendar: Arc<dyn Calendar>,
    /// Random values for IDs.
    pub random: Arc<dyn Random>,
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

        async fn start_application(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::StartApplication>,
            request: StartApplicationRequest,
        ) -> Result<StartApplicationResponse, Halt<LendingError>> {
            let (principal, asked) = (admitted.principal(), &request);
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.start(ctx, principal, asked, once).await
                })
                .await;
            done.map_err(|fault| halt(fault, None))
        }

        async fn save_step(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::SaveStep>,
            request: SaveStepRequest,
        ) -> Result<SaveStepResponse, Halt<LendingError>> {
            let (principal, asked) = (admitted.principal(), &request);
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.save_step_of(ctx, principal, asked, once).await
                })
                .await;
            done.map_err(|fault| halt(fault, Some(request.application_id)))
        }

        async fn submit_application(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::SubmitApplication>,
            request: SubmitApplicationRequest,
        ) -> Result<SubmitApplicationResponse, Halt<LendingError>> {
            let (principal, asked) = (admitted.principal(), &request);
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.submit(ctx, principal, asked, once).await
                })
                .await;
            let done: Result<SubmitApplicationResponse, _> = done;
            let answer = done.map_err(|fault| halt(fault, Some(request.application_id)))?;
            // The message is owed by the database; here it is only sent without waiting for
            // the upkeep.
            if !answer.application.missing_documents.is_empty() {
                let id = request.application_id.to_string();
                drop(self.send_notices(ctx, &id).await);
            }
            Ok(answer)
        }

        async fn withdraw_application(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::WithdrawApplication>,
            request: WithdrawApplicationRequest,
        ) -> Result<WithdrawApplicationResponse, Halt<LendingError>> {
            let (principal, asked) = (admitted.principal(), &request);
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.withdraw(ctx, principal, asked, once).await
                })
                .await;
            done.map_err(|fault| halt(fault, Some(request.application_id)))
        }

        async fn decide_application(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::DecideApplication>,
            request: DecideApplicationRequest,
        ) -> Result<DecideApplicationResponse, Halt<LendingError>> {
            let asked = &request;
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.decide_by_staff(ctx, admitted, asked, once).await
                })
                .await;
            done.map_err(|fault| halt(fault, Some(request.application_id)))
        }

        async fn open_offer(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::OpenOffer>,
            request: OpenOfferRequest,
        ) -> Result<OpenOfferResponse, Refusal<LendingError>> {
            self.open(tx, admitted, &request).await.map_err(refusal)
        }

        async fn accept_offer(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::AcceptOffer>,
            request: AcceptOfferRequest,
        ) -> Result<AcceptOfferResponse, Halt<LendingError>> {
            let asked = &request;
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.accept(ctx, admitted, asked, once).await
                })
                .await;
            let done: Result<AcceptOfferResponse, _> = done;
            let answer = done.map_err(|fault| halt(fault, Some(request.application_id)))?;
            // The payout is owed by the database; here it is only sent without waiting for
            // the upkeep.
            drop(self.follow_payout(ctx, answer.loan_id).await);
            Ok(answer)
        }

        async fn prepare_repayment(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::PrepareRepayment>,
            request: PrepareRepaymentRequest,
        ) -> Result<PrepareRepaymentResponse, Refusal<LendingError>> {
            let quote = self.quote(ctx, admitted.principal(), &request).await;
            quote.map_err(refusal)
        }

        async fn set_auto_repayment(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::SetAutoRepayment>,
            request: SetAutoRepaymentRequest,
        ) -> Result<SetAutoRepaymentResponse, Halt<LendingError>> {
            let (principal, asked) = (admitted.principal(), &request);
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.set_auto(ctx, principal, asked, once).await
                })
                .await;
            done.map_err(|fault| halt(fault, None))
        }

        async fn request_review(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::RequestReview>,
            request: RequestReviewRequest,
        ) -> Result<RequestReviewResponse, Refusal<LendingError>> {
            self.review(tx, admitted, &request).await.map_err(refusal)
        }

        async fn cancel_loan(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::CancelLoan>,
            request: CancelLoanRequest,
        ) -> Result<CancelLoanResponse, Halt<LendingError>> {
            let (principal, asked) = (admitted.principal(), &request);
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.cancel(ctx, principal, asked, once).await
                })
                .await;
            done.map_err(|fault| halt(fault, None))
        }

        async fn request_hardship(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::RequestHardship>,
            request: RequestHardshipRequest,
        ) -> Result<RequestHardshipResponse, Refusal<LendingError>> {
            self.ask_help(tx, admitted, &request).await.map_err(refusal)
        }

        async fn decide_hardship(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::DecideHardship>,
            request: DecideHardshipRequest,
        ) -> Result<DecideHardshipResponse, Halt<LendingError>> {
            let asked = &request;
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.decide_help(ctx, admitted, asked, once).await
                })
                .await;
            done.map_err(|fault| halt(fault, None))
        }

        async fn accept_hardship_option(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::AcceptHardshipOption>,
            request: AcceptHardshipOptionRequest,
        ) -> Result<AcceptHardshipOptionResponse, Halt<LendingError>> {
            let (principal, asked) = (admitted.principal(), &request);
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.accept_help(ctx, principal, asked, once).await
                })
                .await;
            done.map_err(|fault| halt(fault, None))
        }

        async fn check_cover(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::CheckCover>,
            request: CheckCoverRequest,
        ) -> Result<CheckCoverResponse, Refusal<LendingError>> {
            let found = self.cover(ctx, admitted.principal(), &request).await;
            found.map_err(refusal)
        }

        async fn get_application(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::GetApplication>,
            request: GetApplicationRequest,
        ) -> Result<GetApplicationResponse, Refusal<LendingError>> {
            let now = self.outside.clock.now();
            let found = self.application(ctx, admitted.principal(), &request, now);
            found.await.map_err(refusal)
        }

        async fn list_applications(
            &self,
            ctx: &mut Context,
            _: &Admitted<op::ListApplications>,
            request: ListApplicationsRequest,
        ) -> Result<ListApplicationsResponse, Refusal<LendingError>> {
            let now = self.outside.clock.now();
            self.applications(ctx, &request, now).await.map_err(refusal)
        }
        async fn run_day_end(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::RunDayEnd>,
            request: RunDayEndRequest,
        ) -> Result<RunDayEndResponse, Halt<LendingError>> {
            let asked = &request;
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.run_day(ctx, asked, once).await
                })
                .await;
            done.map_err(|fault| halt(fault, None))
        }

        async fn stop_penalty(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::StopPenalty>,
            request: StopPenaltyRequest,
        ) -> Result<StopPenaltyResponse, Refusal<LendingError>> {
            self.stop(tx, admitted, &request).await.map_err(refusal)
        }

        async fn record_contact(
            &self,
            tx: &mut <DbStore as Store>::Transaction<'_>,
            admitted: &Admitted<op::RecordContact>,
            request: RecordContactRequest,
        ) -> Result<RecordContactResponse, Refusal<LendingError>> {
            self.contact(tx, admitted, &request).await.map_err(refusal)
        }

        async fn get_allowance(
            &self,
            ctx: &mut Context,
            _: &Admitted<op::GetAllowance>,
            request: GetAllowanceRequest,
        ) -> Result<GetAllowanceResponse, Refusal<LendingError>> {
            self.allowance_of(ctx, &request).await.map_err(refusal)
        }

        async fn release_allowance(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::ReleaseAllowance>,
            request: ReleaseAllowanceRequest,
        ) -> Result<ReleaseAllowanceResponse, Halt<LendingError>> {
            let asked = &request;
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.release(ctx, admitted, asked, once).await
                })
                .await;
            done.map_err(|fault| halt(fault, None))
        }

        async fn get_loan(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::GetLoan>,
            request: GetLoanRequest,
        ) -> Result<GetLoanResponse, Refusal<LendingError>> {
            let now = self.outside.clock.now();
            let found = self.one_loan(ctx, admitted.principal(), &request, now);
            found.await.map_err(refusal)
        }

        async fn list_loans(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::ListLoans>,
            request: ListLoansRequest,
        ) -> Result<ListLoansResponse, Refusal<LendingError>> {
            let now = self.outside.clock.now();
            let found = self.loans(ctx, admitted.principal(), &request, now);
            found.await.map_err(refusal)
        }

        async fn write_off(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::WriteOff>,
            request: WriteOffRequest,
        ) -> Result<WriteOffResponse, Halt<LendingError>> {
            let asked = &request;
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.write_off_of(ctx, admitted, asked, once).await
                })
                .await;
            done.map_err(|fault| halt(fault, None))
        }

        async fn confirm_fraud(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::ConfirmFraud>,
            request: ConfirmFraudRequest,
        ) -> Result<ConfirmFraudResponse, Halt<LendingError>> {
            let asked = &request;
            let done = self
                .once(ctx, admitted, asked, async |ctx, once| {
                    self.confirm_fraud_of(ctx, admitted, asked, once).await
                })
                .await;
            done.map_err(|fault| halt(fault, None))
        }
    }
    writes invite_guarantor(op::InviteGuarantor, InviteGuarantorRequest) -> InviteGuarantorResponse;
    acts answer_guarantee(op::AnswerGuarantee, AnswerGuaranteeRequest) -> AnswerGuaranteeResponse;
    writes dispute_record(op::DisputeRecord, DisputeRecordRequest) -> DisputeRecordResponse;
    writes decide_dispute(op::DecideDispute, DecideDisputeRequest) -> DecideDisputeResponse;
}
