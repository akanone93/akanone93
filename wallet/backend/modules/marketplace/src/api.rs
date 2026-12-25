// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`: its line leaves the
//! list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::{MovementId, OfferId, PartnerId};

use crate::MarketModule;
use crate::fault::{halt, refusal};
use crate::{
    ApplyAsPartnerRequest, ApplyAsPartnerResponse, ApproveMandateRequest, ApproveMandateResponse,
    CancelPaymentRequest, CancelPaymentResponse, ChargeMandateRequest, ChargeMandateResponse,
    ConfirmDeletionRequest, ConfirmDeletionResponse, CreateReferralRequest, CreateReferralResponse,
    DecidePartnerRequest, DecidePartnerResponse, EndMandateRequest, EndMandateResponse,
    ExchangeCodeRequest, ExchangeCodeResponse, GetHealthRequest, GetHealthResponse,
    GetOfferReportRequest, GetOfferReportResponse, GetPartnerRequest, GetPartnerResponse,
    GetPaymentStateRequest, GetPaymentStateResponse, GetPointsRequest, GetPointsResponse,
    GetProfileRequest, GetProfileResponse, GetStatementRequest, GetStatementResponse,
    GetTestAreaRequest, GetTestAreaResponse, GetVersionRequest, GetVersionResponse,
    ListAccessRequest, ListAccessResponse, ListAllOffersRequest, ListAllOffersResponse,
    ListDataRequestsRequest, ListDataRequestsResponse, ListMiniAppsRequest, ListMiniAppsResponse,
    ListOffersRequest, ListOffersResponse, ListPartnersRequest, ListPartnersResponse,
    ListPaymentsRequest, ListPaymentsResponse, ListVersionsRequest, ListVersionsResponse,
    MarketApi, MarketError, OpenMiniAppRequest, OpenMiniAppResponse, PauseOfferRequest,
    PauseOfferResponse, PreparePaymentRequest, PreparePaymentResponse, PutContactsRequest,
    PutContactsResponse, PutMiniAppRequest, PutMiniAppResponse, PutOfferRequest, PutOfferResponse,
    RedeemPointsRequest, RedeemPointsResponse, RefundPaymentRequest, RefundPaymentResponse,
    RequestPaymentRequest, RequestPaymentResponse, RequestScopesRequest, RequestScopesResponse,
    ResetTestAreaRequest, ResetTestAreaResponse, ResumeMiniAppRequest, ResumeMiniAppResponse,
    ReviewVersionRequest, ReviewVersionResponse, RotateKeyRequest, RotateKeyResponse,
    StartRolloutRequest, StartRolloutResponse, StopMiniAppRequest, StopMiniAppResponse,
    SubmitVersionRequest, SubmitVersionResponse, op,
};

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<MarketError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<MarketError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<MarketError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

impl MarketApi for MarketModule {
    type Store = DbStore;

    async fn apply_as_partner(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApplyAsPartner>,
        request: ApplyAsPartnerRequest,
    ) -> Result<ApplyAsPartnerResponse, Halt<MarketError>> {
        let id = PartnerId::new(&*self.clock, &*self.random);
        let done = self.apply(ctx, admitted, &request, id).await;
        done.map_err(|fault| halt(fault, &id.to_string()))
    }

    async fn get_partner(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPartner>,
        request: GetPartnerRequest,
    ) -> Result<GetPartnerResponse, Refusal<MarketError>> {
        self.record(ctx, admitted, &request).await.map_err(refusal)
    }

    async fn put_contacts(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PutContacts>,
        request: PutContactsRequest,
    ) -> Result<PutContactsResponse, Refusal<MarketError>> {
        self.contacts(tx, admitted, &request).await.map_err(refusal)
    }

    async fn get_test_area(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetTestArea>,
        request: GetTestAreaRequest,
    ) -> Result<GetTestAreaResponse, Refusal<MarketError>> {
        self.test_area(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn reset_test_area(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ResetTestArea>,
        request: ResetTestAreaRequest,
    ) -> Result<ResetTestAreaResponse, Refusal<MarketError>> {
        self.reset_area(tx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn list_partners(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListPartners>,
        request: ListPartnersRequest,
    ) -> Result<ListPartnersResponse, Refusal<MarketError>> {
        self.list(ctx, &request).await.map_err(refusal)
    }

    async fn decide_partner(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecidePartner>,
        request: DecidePartnerRequest,
    ) -> Result<DecidePartnerResponse, Halt<MarketError>> {
        let record = request.partner_id.to_string();
        let done = self.decide(ctx, admitted, &request).await;
        done.map_err(|fault| halt(fault, &record))
    }

    async fn put_mini_app(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PutMiniApp>,
        request: PutMiniAppRequest,
    ) -> Result<PutMiniAppResponse, Refusal<MarketError>> {
        self.put_app(tx, admitted, &request).await.map_err(refusal)
    }

    async fn submit_version(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitVersion>,
        request: SubmitVersionRequest,
    ) -> Result<SubmitVersionResponse, Halt<MarketError>> {
        let record = request.mini_app_id.to_string();
        let done = self.submit(ctx, admitted, &request).await;
        done.map_err(|fault| halt(fault, &record))
    }

    async fn start_rollout(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::StartRollout>,
        request: StartRolloutRequest,
    ) -> Result<StartRolloutResponse, Refusal<MarketError>> {
        self.start_rollout(tx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn list_versions(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListVersions>,
        request: ListVersionsRequest,
    ) -> Result<ListVersionsResponse, Refusal<MarketError>> {
        self.versions(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn get_version(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetVersion>,
        request: GetVersionRequest,
    ) -> Result<GetVersionResponse, Refusal<MarketError>> {
        self.version(ctx, admitted, &request).await.map_err(refusal)
    }

    async fn review_version(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ReviewVersion>,
        request: ReviewVersionRequest,
    ) -> Result<ReviewVersionResponse, Refusal<MarketError>> {
        self.review(tx, admitted, &request).await.map_err(refusal)
    }

    async fn stop_mini_app(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::StopMiniApp>,
        request: StopMiniAppRequest,
    ) -> Result<StopMiniAppResponse, Refusal<MarketError>> {
        self.stop(tx, admitted, &request).await.map_err(refusal)
    }

    async fn resume_mini_app(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ResumeMiniApp>,
        request: ResumeMiniAppRequest,
    ) -> Result<ResumeMiniAppResponse, Halt<MarketError>> {
        let partner = request.partner_id.map(|id| id.to_string());
        let record = partner.or_else(|| request.mini_app_id.map(|id| id.to_string()));
        let done = self.resume(ctx, admitted, &request).await;
        done.map_err(|fault| halt(fault, &record.unwrap_or_default()))
    }

    async fn open_mini_app(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::OpenMiniApp>,
        request: OpenMiniAppRequest,
    ) -> Result<OpenMiniAppResponse, Halt<MarketError>> {
        let record = request.mini_app_id.to_string();
        let done = self.open(ctx, admitted, &request).await;
        done.map_err(|fault| halt(fault, &record))
    }

    async fn request_scopes(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestScopes>,
        request: RequestScopesRequest,
    ) -> Result<RequestScopesResponse, Halt<MarketError>> {
        let done = self.scopes(ctx, admitted, &request).await;
        done.map_err(|fault| halt(fault, ""))
    }
    async fn exchange_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ExchangeCode>,
        request: ExchangeCodeRequest,
    ) -> Result<ExchangeCodeResponse, Halt<MarketError>> {
        let done = self.exchange(ctx, admitted, &request).await;
        done.map_err(|fault| halt(fault, ""))
    }
    async fn get_profile(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetProfile>,
        request: GetProfileRequest,
    ) -> Result<GetProfileResponse, Halt<MarketError>> {
        let done = self.profile(ctx, admitted, &request).await;
        done.map_err(|fault| halt(fault, ""))
    }
    async fn confirm_deletion(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ConfirmDeletion>,
        request: ConfirmDeletionRequest,
    ) -> Result<ConfirmDeletionResponse, Refusal<MarketError>> {
        self.deleted(tx, admitted, &request).await.map_err(refusal)
    }
    async fn list_access(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListAccess>,
        request: ListAccessRequest,
    ) -> Result<ListAccessResponse, Refusal<MarketError>> {
        self.accesses(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }
    async fn list_data_requests(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListDataRequests>,
        request: ListDataRequestsRequest,
    ) -> Result<ListDataRequestsResponse, Refusal<MarketError>> {
        self.data_requests(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }
    async fn request_payment(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RequestPayment>,
        request: RequestPaymentRequest,
    ) -> Result<RequestPaymentResponse, Refusal<MarketError>> {
        self.ask_payment(tx, admitted, &request)
            .await
            .map_err(refusal)
    }
    async fn get_payment_state(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPaymentState>,
        request: GetPaymentStateRequest,
    ) -> Result<GetPaymentStateResponse, Refusal<MarketError>> {
        self.payment_state(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }
    async fn cancel_payment(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CancelPayment>,
        request: CancelPaymentRequest,
    ) -> Result<CancelPaymentResponse, Refusal<MarketError>> {
        self.cancel(tx, admitted, &request).await.map_err(refusal)
    }
    async fn refund_payment(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RefundPayment>,
        request: RefundPaymentRequest,
    ) -> Result<RefundPaymentResponse, Halt<MarketError>> {
        let done = self.refund(ctx, admitted, &request).await;
        done.map_err(|fault| halt(fault, ""))
    }
    async fn prepare_payment(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PreparePayment>,
        request: PreparePaymentRequest,
    ) -> Result<PreparePaymentResponse, Halt<MarketError>> {
        let done = self.prepare(ctx, admitted, &request).await;
        done.map_err(|fault| halt(fault, ""))
    }
    async fn list_payments(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPayments>,
        request: ListPaymentsRequest,
    ) -> Result<ListPaymentsResponse, Refusal<MarketError>> {
        self.payments(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }
    async fn approve_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApproveMandate>,
        request: ApproveMandateRequest,
    ) -> Result<ApproveMandateResponse, Halt<MarketError>> {
        let done = self.approve_terms(ctx, admitted, &request).await;
        done.map_err(|fault| halt(fault, ""))
    }
    async fn charge_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ChargeMandate>,
        request: ChargeMandateRequest,
    ) -> Result<ChargeMandateResponse, Halt<MarketError>> {
        let done = self.charge(ctx, admitted, &request).await;
        done.map_err(|fault| halt(fault, ""))
    }
    async fn end_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndMandate>,
        request: EndMandateRequest,
    ) -> Result<EndMandateResponse, Halt<MarketError>> {
        let done = self.end_terms(ctx, admitted, &request).await;
        done.map_err(|fault| halt(fault, ""))
    }
    async fn list_mini_apps(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListMiniApps>,
        request: ListMiniAppsRequest,
    ) -> Result<ListMiniAppsResponse, Refusal<MarketError>> {
        self.listing(ctx, admitted, &request).await.map_err(refusal)
    }
    async fn get_health(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetHealth>,
        request: GetHealthRequest,
    ) -> Result<GetHealthResponse, Refusal<MarketError>> {
        self.partner_health(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }
    async fn get_statement(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetStatement>,
        request: GetStatementRequest,
    ) -> Result<GetStatementResponse, Refusal<MarketError>> {
        self.statement(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }
    async fn list_offers(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListOffers>,
        request: ListOffersRequest,
    ) -> Result<ListOffersResponse, Refusal<MarketError>> {
        self.offers_for(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn put_offer(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PutOffer>,
        request: PutOfferRequest,
    ) -> Result<PutOfferResponse, Halt<MarketError>> {
        let id = OfferId::new(&*self.clock, &*self.random);
        let record = request.offer_id.unwrap_or(id).to_string();
        let done = self.put_offer_of(ctx, admitted, &request, id).await;
        done.map_err(|fault| halt(fault, &record))
    }

    async fn pause_offer(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PauseOffer>,
        request: PauseOfferRequest,
    ) -> Result<PauseOfferResponse, Refusal<MarketError>> {
        self.pause(tx, admitted, &request).await.map_err(refusal)
    }

    async fn list_all_offers(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListAllOffers>,
        request: ListAllOffersRequest,
    ) -> Result<ListAllOffersResponse, Refusal<MarketError>> {
        self.all_offers(ctx, &request).await.map_err(refusal)
    }

    async fn get_offer_report(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetOfferReport>,
        request: GetOfferReportRequest,
    ) -> Result<GetOfferReportResponse, Refusal<MarketError>> {
        self.offer_report(ctx, &request).await.map_err(refusal)
    }

    async fn get_points(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPoints>,
        request: GetPointsRequest,
    ) -> Result<GetPointsResponse, Refusal<MarketError>> {
        self.points(ctx, admitted, &request).await.map_err(refusal)
    }

    async fn redeem_points(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RedeemPoints>,
        request: RedeemPointsRequest,
    ) -> Result<RedeemPointsResponse, Halt<MarketError>> {
        let id = MovementId::new(&*self.clock, &*self.random);
        let done = self.redeem(ctx, admitted, &request, id).await;
        done.map_err(|fault| halt(fault, &id.to_string()))
    }
    async fn create_referral(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CreateReferral>,
        request: CreateReferralRequest,
    ) -> Result<CreateReferralResponse, Refusal<MarketError>> {
        self.referral(tx, admitted, &request).await.map_err(refusal)
    }
    unbuilt!(writes rotate_key(op::RotateKey, RotateKeyRequest) -> RotateKeyResponse);
}
