// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and its operations.

use kit_flow::Boundaries;
use std::sync::Arc;

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::Context;
use kit_ids::{Clock, Random};

use crate::fault::{Fault, refusal};
use crate::ports::{Pack, Ports};
use crate::secrets::Secrets;
use crate::{
    ApproveDataReviewRequest, ApproveDataReviewResponse, CancelApplicationRequest,
    CancelApplicationResponse, CancelClosureRequest, CancelClosureResponse,
    DecideApplicationRequest, DecideApplicationResponse, GetApplicationRequest,
    GetApplicationResponse, GetClosureRequest, GetClosureResponse, GetMeasuresRequest,
    GetMeasuresResponse, GetRequirementsRequest, GetRequirementsResponse, GetStandingRequest,
    GetStandingResponse, LinkCustomerRequest, LinkCustomerResponse, ListApplicationsRequest,
    ListApplicationsResponse, ListClosuresRequest, ListClosuresResponse, ListJourneysRequest,
    ListJourneysResponse, OnboardingApi, OnboardingError, OpenImageRequest, OpenImageResponse,
    PutJourneyRequest, PutJourneyResponse, RequestClosureRequest, RequestClosureResponse,
    ResumeRequest, ResumeResponse, StartAssistedRequest, StartAssistedResponse, StartRequest,
    StartResponse, StartUpgradeRequest, StartUpgradeResponse, SubmitStepRequest,
    SubmitStepResponse, op,
};

/// The module over its database and the modules around it.
pub struct OnboardingModule<P> {
    pub(crate) ports: Arc<P>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) secrets: Arc<Secrets>,
    pub(crate) boundaries: Boundaries,
}

impl<P> Clone for OnboardingModule<P> {
    fn clone(&self) -> Self {
        Self {
            ports: Arc::clone(&self.ports),
            clock: Arc::clone(&self.clock),
            random: Arc::clone(&self.random),
            secrets: Arc::clone(&self.secrets),
            boundaries: self.boundaries.clone(),
        }
    }
}

impl<P> core::fmt::Debug for OnboardingModule<P> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("OnboardingModule")
    }
}

impl<P: Ports> OnboardingModule<P> {
    /// The module over the others it needs.
    pub fn new(
        ports: Arc<P>,
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        secrets: Secrets,
    ) -> Self {
        Self {
            ports,
            clock,
            random,
            secrets: Arc::new(secrets),
            boundaries: Boundaries::default(),
        }
    }

    /// Tells this register of each step boundary from now on (`VER-050`).
    pub fn watched_by(&mut self, boundaries: Boundaries) {
        self.boundaries = boundaries;
    }

    pub(crate) async fn pack(&self) -> Result<Pack, Fault> {
        let pack = self.ports.pack().await.ok_or(Fault::unanswered())?;
        if crate::rules::levels_defined(&pack.levels, &pack.levels_used) {
            Ok(pack)
        } else {
            Err(Fault::unanswered())
        }
    }
}

type Tx<'a> = <DbStore as Store>::Transaction<'a>;

macro_rules! built {
    (reads $method:ident($op:ident, $request:ty) -> $answer:ty = $work:ident) => {
        async fn $method(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::$op>,
            request: $request,
        ) -> Result<$answer, Refusal<OnboardingError>> {
            self.$work(ctx, admitted, request).await.map_err(refusal)
        }
    };
    (writes $method:ident($op:ident, $request:ty) -> $answer:ty = $work:ident) => {
        async fn $method(
            &self,
            tx: &mut Tx<'_>,
            admitted: &Admitted<op::$op>,
            request: $request,
        ) -> Result<$answer, Refusal<OnboardingError>> {
            self.$work(tx, admitted, request).await.map_err(refusal)
        }
    };
    (acts $method:ident($op:ident, $request:ty) -> $answer:ty = $work:ident) => {
        async fn $method(
            &self,
            ctx: &mut Context,
            admitted: &Admitted<op::$op>,
            request: $request,
        ) -> Result<$answer, Halt<OnboardingError>> {
            let done = self.$work(ctx, admitted, request).await;
            done.map_err(|fault| refusal(fault).into())
        }
    };
}

impl<P: Ports> OnboardingApi for OnboardingModule<P> {
    type Store = DbStore;

    built!(reads get_requirements(GetRequirements, GetRequirementsRequest) -> GetRequirementsResponse = requirements_of);
    built!(acts start(Start, StartRequest) -> StartResponse = start_application);
    built!(acts submit_step(SubmitStep, SubmitStepRequest) -> SubmitStepResponse = submit);
    built!(reads get_application(GetApplication, GetApplicationRequest) -> GetApplicationResponse = application);
    built!(reads get_standing(GetStanding, GetStandingRequest) -> GetStandingResponse = standing_of);
    built!(reads resume(Resume, ResumeRequest) -> ResumeResponse = resumed);
    built!(writes cancel_application(CancelApplication, CancelApplicationRequest) -> CancelApplicationResponse = cancel);
    built!(writes start_upgrade(StartUpgrade, StartUpgradeRequest) -> StartUpgradeResponse = upgrade);
    built!(writes decide_application(DecideApplication, DecideApplicationRequest) -> DecideApplicationResponse = decide);
    built!(writes open_image(OpenImage, OpenImageRequest) -> OpenImageResponse = image);
    built!(acts approve_data_review(ApproveDataReview, ApproveDataReviewRequest) -> ApproveDataReviewResponse = data_review_approved);
    built!(reads list_applications(ListApplications, ListApplicationsRequest) -> ListApplicationsResponse = listed);
    built!(writes put_journey(PutJourney, PutJourneyRequest) -> PutJourneyResponse = journey_put);
    built!(reads list_journeys(ListJourneys, ListJourneysRequest) -> ListJourneysResponse = journeys_listed);

    built!(reads list_closures(ListClosures, ListClosuresRequest) -> ListClosuresResponse = closures_listed);
    built!(acts request_closure(RequestClosure, RequestClosureRequest) -> RequestClosureResponse = request_close);
    built!(reads get_closure(GetClosure, GetClosureRequest) -> GetClosureResponse = closure_of);
    built!(acts cancel_closure(CancelClosure, CancelClosureRequest) -> CancelClosureResponse = undo_close);

    built!(acts link_customer(LinkCustomer, LinkCustomerRequest) -> LinkCustomerResponse = link);
    built!(acts start_assisted(StartAssisted, StartAssistedRequest) -> StartAssistedResponse = capture);
    built!(reads get_measures(GetMeasures, GetMeasuresRequest) -> GetMeasuresResponse = measures);
}
