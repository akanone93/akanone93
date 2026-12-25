// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module, the operations and what they share. An operation that is not built yet answers
//! `FeatureDisabled`: its line leaves the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use std::sync::Arc;

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ClosureParticipant, ListObligationsRequest,
    ListObligationsResponse, op as closure,
};
use kit_contract::{Admitted, Caller, DbStore, Declared, Halt, NoError, Refusal, Store, Wire};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_flow::Boundaries;
use kit_ids::{Clock, PartnerId, PartyId, Random};

use crate::fault::{halt, refusal};
use crate::{
    ApplyAsPartnerRequest, ApplyAsPartnerResponse, ApproveMandateRequest, ApproveMandateResponse,
    CancelPaymentRequest, CancelPaymentResponse, ChargeMandateRequest, ChargeMandateResponse,
    Company, ConfirmDeletionRequest, ConfirmDeletionResponse, CreateReferralRequest,
    CreateReferralResponse, DecidePartnerRequest, DecidePartnerResponse, EndMandateRequest,
    EndMandateResponse, ExchangeCodeRequest, ExchangeCodeResponse, Fault, GetHealthRequest,
    GetHealthResponse, GetOfferReportRequest, GetOfferReportResponse, GetPartnerRequest,
    GetPartnerResponse, GetPaymentStateRequest, GetPaymentStateResponse, GetPointsRequest,
    GetPointsResponse, GetProfileRequest, GetProfileResponse, GetStatementRequest,
    GetStatementResponse, GetTestAreaRequest, GetTestAreaResponse, GetVersionRequest,
    GetVersionResponse, ListAccessRequest, ListAccessResponse, ListAllOffersRequest,
    ListAllOffersResponse, ListDataRequestsRequest, ListDataRequestsResponse, ListMiniAppsRequest,
    ListMiniAppsResponse, ListOffersRequest, ListOffersResponse, ListPartnersRequest,
    ListPartnersResponse, ListPaymentsRequest, ListPaymentsResponse, ListVersionsRequest,
    ListVersionsResponse, MarketApi, MarketError, OpenMiniAppRequest, OpenMiniAppResponse, Outside,
    PauseOfferRequest, PauseOfferResponse, PreparePaymentRequest, PreparePaymentResponse,
    PutContactsRequest, PutContactsResponse, PutMiniAppRequest, PutMiniAppResponse,
    PutOfferRequest, PutOfferResponse, RedeemPointsRequest, RedeemPointsResponse,
    RefundPaymentRequest, RefundPaymentResponse, RequestPaymentRequest, RequestPaymentResponse,
    RequestScopesRequest, RequestScopesResponse, ResetTestAreaRequest, ResetTestAreaResponse,
    ResumeMiniAppRequest, ResumeMiniAppResponse, ReviewVersionRequest, ReviewVersionResponse,
    RotateKeyRequest, RotateKeyResponse, Settings, StartRolloutRequest, StartRolloutResponse,
    StopMiniAppRequest, StopMiniAppResponse, SubmitVersionRequest, SubmitVersionResponse, op,
};

/// The module over its database. It keeps nothing in memory.
#[derive(Clone)]
pub struct MarketModule {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) settings: Arc<Settings>,
    pub(crate) outside: Arc<dyn Outside>,
    pub(crate) company: Arc<dyn Company>,
    pub(crate) boundaries: Boundaries,
    /// Of this running program only: the codes of `RequestScopes` are made with it.
    pub(crate) secret: Arc<str>,
}

impl MarketModule {
    /// The module with its settings and the others that it asks.
    ///
    /// # Errors
    /// The key of a setting that is out of its bounds.
    pub fn new(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        settings: Settings,
        outside: Arc<dyn Outside>,
        company: Arc<dyn Company>,
    ) -> Result<Self, &'static str> {
        settings.check()?;
        let mut secret = [0; 32];
        random.fill(&mut secret);
        let secret = secret.iter().map(|byte| format!("{byte:02x}"));
        Ok(Self {
            secret: secret.collect::<String>().into(),
            clock,
            random,
            settings: Arc::new(settings),
            outside,
            company,
            boundaries: Boundaries::default(),
        })
    }

    /// The same module, whose step boundaries a test watches.
    #[must_use]
    pub fn watched_by(mut self, boundaries: Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }

    /// The organisation for which a person acts and that person, if `business` says that the
    /// person holds the right there (`MKT-120`).
    pub(crate) async fn acting<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        right: &'static str,
    ) -> Result<(PartyId, PartyId), Fault> {
        let principal = admitted.principal();
        let whom = principal.acting_for().ok_or(Fault::not_allowed())?.whom();
        let organisation = PartyId::parse(&whom.to_string()).map_err(|_| Fault::not_allowed())?;
        let person = session_party(admitted)?;
        if !self.company.holds(organisation, person, right).await? {
            return Err(Fault::not_allowed());
        }
        Ok((organisation, person))
    }
}

impl core::fmt::Debug for MarketModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("MarketModule")
    }
}

/// The person who has signed in.
pub(crate) fn session_party<O: Declared>(admitted: &Admitted<O>) -> Result<PartyId, Fault> {
    let session = admitted.evidence().session();
    session
        .map(kit_contract::Session::party)
        .ok_or(Fault::General(GeneralError::NotAuthenticated))
}

pub(crate) fn is_staff<O: Declared>(admitted: &Admitted<O>) -> bool {
    admitted.principal().caller() == Caller::Staff
}

pub(crate) fn one_staff<O: Declared>(admitted: &Admitted<O>) -> Result<String, Fault> {
    let signed = admitted.evidence().signed().ok_or(Fault::not_allowed())?;
    Ok(signed.staff().to_string())
}

/// The two different persons of the staff who have signed.
pub(crate) fn two_staff<O: Declared>(admitted: &Admitted<O>) -> Result<(String, String), Fault> {
    let signed = admitted.evidence().signed().ok_or(Fault::not_allowed())?;
    let second = signed.second().filter(|second| *second != signed.staff());
    let second = second.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
    Ok((signed.staff().to_string(), second.to_string()))
}

/// The one column of the only row.
pub(crate) fn one_row(rows: Vec<(String,)>) -> Option<String> {
    rows.into_iter().next().map(|row| row.0)
}

/// An answer that this program has written, in the form of its type.
pub(crate) fn read_answer<A: Wire>(json: &str) -> Result<A, Fault> {
    let value = serde_json::from_str(json).map_err(|_| Fault::Damaged("answer"))?;
    A::accept(value).map_err(|_| Fault::Damaged("answer"))
}

/// Mandates and access end here when they are built.
impl ClosureParticipant for MarketModule {
    type Store = DbStore;

    async fn list_obligations(
        &self,
        _: &mut Context,
        _: &Admitted<closure::ListObligations>,
        _: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Refusal<NoError>> {
        Err(GeneralError::FeatureDisabled.into())
    }

    async fn close(
        &self,
        _: &mut Context,
        _: &Admitted<closure::Close>,
        _: CloseRequest,
    ) -> Result<CloseResponse, Halt<NoError>> {
        Err(Refusal::from(GeneralError::FeatureDisabled).into())
    }
}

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
    unbuilt!(reads list_mini_apps(op::ListMiniApps, ListMiniAppsRequest) -> ListMiniAppsResponse);
    unbuilt!(writes request_payment(op::RequestPayment, RequestPaymentRequest) -> RequestPaymentResponse);
    unbuilt!(reads get_payment_state(op::GetPaymentState, GetPaymentStateRequest) -> GetPaymentStateResponse);
    unbuilt!(writes cancel_payment(op::CancelPayment, CancelPaymentRequest) -> CancelPaymentResponse);
    unbuilt!(acts refund_payment(op::RefundPayment, RefundPaymentRequest) -> RefundPaymentResponse);
    unbuilt!(acts prepare_payment(op::PreparePayment, PreparePaymentRequest) -> PreparePaymentResponse);
    unbuilt!(acts approve_mandate(op::ApproveMandate, ApproveMandateRequest) -> ApproveMandateResponse);
    unbuilt!(acts charge_mandate(op::ChargeMandate, ChargeMandateRequest) -> ChargeMandateResponse);
    unbuilt!(reads list_payments(op::ListPayments, ListPaymentsRequest) -> ListPaymentsResponse);
    unbuilt!(acts end_mandate(op::EndMandate, EndMandateRequest) -> EndMandateResponse);
    unbuilt!(reads list_offers(op::ListOffers, ListOffersRequest) -> ListOffersResponse);
    unbuilt!(acts put_offer(op::PutOffer, PutOfferRequest) -> PutOfferResponse);
    unbuilt!(writes pause_offer(op::PauseOffer, PauseOfferRequest) -> PauseOfferResponse);
    unbuilt!(reads list_all_offers(op::ListAllOffers, ListAllOffersRequest) -> ListAllOffersResponse);
    unbuilt!(reads get_offer_report(op::GetOfferReport, GetOfferReportRequest) -> GetOfferReportResponse);
    unbuilt!(reads get_points(op::GetPoints, GetPointsRequest) -> GetPointsResponse);
    unbuilt!(acts redeem_points(op::RedeemPoints, RedeemPointsRequest) -> RedeemPointsResponse);
    unbuilt!(writes create_referral(op::CreateReferral, CreateReferralRequest) -> CreateReferralResponse);
    unbuilt!(reads get_health(op::GetHealth, GetHealthRequest) -> GetHealthResponse);
    unbuilt!(reads get_statement(op::GetStatement, GetStatementRequest) -> GetStatementResponse);
    unbuilt!(writes rotate_key(op::RotateKey, RotateKeyRequest) -> RotateKeyResponse);
}
