// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations.

use kit_flow::Boundaries;
use std::sync::Arc;

use kit_contract::{Admitted, DbStore, Refusal, Store};
use kit_db::{Cause, Context};
use kit_ids::{Clock, Random};

use crate::fault::{Fault, refusal};
use crate::ports::Ports;
use crate::secrets::Secrets;
#[cfg_attr(
    not(test),
    expect(
        clippy::wildcard_imports,
        reason = "every type of the interface is named by an operation"
    )
)]
use crate::*;

/// The module over its database.
#[derive(Clone)]
pub struct ConsentModule {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) ports: Arc<dyn Ports>,
    pub(crate) secrets: Arc<Secrets>,
    pub(crate) boundaries: Boundaries,
}

impl core::fmt::Debug for ConsentModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ConsentModule")
    }
}

impl ConsentModule {
    /// The module with what it needs from the program.
    #[must_use]
    pub fn new(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        ports: Arc<dyn Ports>,
        secrets: Secrets,
    ) -> Self {
        Self {
            clock,
            random,
            ports,
            secrets: Arc::new(secrets),
            boundaries: Boundaries::default(),
        }
    }

    /// The same module with other answers of the program, such as those for one call.
    #[must_use]
    pub fn with_ports(&self, ports: Arc<dyn Ports>) -> Self {
        Self {
            ports,
            ..self.clone()
        }
    }

    /// Tells this register of each step boundary from now on (`VER-050`).
    pub fn watched_by(&mut self, boundaries: Boundaries) {
        self.boundaries = boundaries;
    }
}

/// The cause of a change that a job of the module makes.
pub(crate) fn cause(name: &'static str) -> Cause {
    Cause::operation(name)
}

type Tx<'a> = <DbStore as Store>::Transaction<'a>;

/// One changing operation: the first answer of its key, or the work.
macro_rules! once {
    ($module:expr, $tx:expr, $admitted:expr, $request:expr, $answer:ty, $work:block) => {{
        let done = async {
            let (key, first) = $module
                .first_answer::<_, $answer>($tx, $admitted, &$request)
                .await?;
            if let Some(first) = first {
                return Ok(first);
            }
            let answer: $answer = $work;
            $module.keep_answer($tx, &key, &answer).await?;
            Ok::<_, Fault>(answer)
        };
        done.await.map_err(refusal)
    }};
}

impl ConsentApi for ConsentModule {
    type Store = DbStore;

    async fn give(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::Give>,
        request: GiveRequest,
    ) -> Result<GiveResponse, Refusal<ConsentError>> {
        once!(self, tx, admitted, request, GiveResponse, {
            let record = self.give_record(tx, admitted, &request).await?;
            GiveResponse { record }
        })
    }

    async fn withdraw(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::Withdraw>,
        request: WithdrawRequest,
    ) -> Result<WithdrawResponse, Refusal<ConsentError>> {
        once!(self, tx, admitted, request, WithdrawResponse, {
            let record = self.withdraw_record(tx, admitted, &request).await?;
            WithdrawResponse { record }
        })
    }

    async fn check(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::Check>,
        request: CheckRequest,
    ) -> Result<CheckResponse, Refusal<ConsentError>> {
        self.allowed(ctx, &request).await.map_err(refusal)
    }

    async fn check_hold(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::CheckHold>,
        request: CheckHoldRequest,
    ) -> Result<CheckHoldResponse, Refusal<ConsentError>> {
        self.under_hold(ctx, &request).await.map_err(refusal)
    }

    async fn list(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::List>,
        request: ListRequest,
    ) -> Result<ListResponse, Refusal<ConsentError>> {
        self.own(admitted, request.party_id).map_err(refusal)?;
        self.records(ctx, &request).await.map_err(refusal)
    }

    async fn list_partner_access(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPartnerAccess>,
        request: ListPartnerAccessRequest,
    ) -> Result<ListPartnerAccessResponse, Refusal<ConsentError>> {
        self.own(admitted, request.party_id).map_err(refusal)?;
        self.partners(ctx, &request).await.map_err(refusal)
    }

    async fn report_use(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReportUse>,
        request: ReportUseRequest,
    ) -> Result<ReportUseResponse, Refusal<ConsentError>> {
        once!(self, tx, admitted, request, ReportUseResponse, {
            let allowed = self.report(tx, &request).await?;
            ReportUseResponse { allowed }
        })
    }

    async fn start_privacy_request(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StartPrivacyRequest>,
        request: StartPrivacyRequestRequest,
    ) -> Result<StartPrivacyRequestResponse, Refusal<ConsentError>> {
        once!(self, tx, admitted, request, StartPrivacyRequestResponse, {
            let request = self.start(tx, admitted, &request).await?;
            StartPrivacyRequestResponse { request }
        })
    }

    async fn get_privacy_request(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPrivacyRequest>,
        request: GetPrivacyRequestRequest,
    ) -> Result<GetPrivacyRequestResponse, Refusal<ConsentError>> {
        let found = self.one(ctx, admitted, request.request_id.as_str()).await;
        let request = found.map_err(refusal)?;
        Ok(GetPrivacyRequestResponse { request })
    }

    async fn list_privacy_requests(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPrivacyRequests>,
        request: ListPrivacyRequestsRequest,
    ) -> Result<ListPrivacyRequestsResponse, Refusal<ConsentError>> {
        self.requests(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn cancel_privacy_request(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CancelPrivacyRequest>,
        request: CancelPrivacyRequestRequest,
    ) -> Result<CancelPrivacyRequestResponse, Refusal<ConsentError>> {
        once!(self, tx, admitted, request, CancelPrivacyRequestResponse, {
            let request = self.cancel(tx, admitted, &request).await?;
            CancelPrivacyRequestResponse { request }
        })
    }

    async fn decide_privacy_request(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DecidePrivacyRequest>,
        request: DecidePrivacyRequestRequest,
    ) -> Result<DecidePrivacyRequestResponse, Refusal<ConsentError>> {
        once!(self, tx, admitted, request, DecidePrivacyRequestResponse, {
            let request = self.decide(tx, admitted, &request).await?;
            DecidePrivacyRequestResponse { request }
        })
    }

    async fn submit_part(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SubmitPart>,
        request: SubmitPartRequest,
    ) -> Result<SubmitPartResponse, Refusal<ConsentError>> {
        once!(self, tx, admitted, request, SubmitPartResponse, {
            self.submit(tx, admitted, &request).await?
        })
    }

    async fn place_hold(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PlaceHold>,
        request: PlaceHoldRequest,
    ) -> Result<PlaceHoldResponse, Refusal<ConsentError>> {
        let done: Result<_, Fault> = self.place(tx, admitted, &request).await;
        done.map_err(refusal)
    }

    async fn lift_hold(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::LiftHold>,
        request: LiftHoldRequest,
    ) -> Result<LiftHoldResponse, Refusal<ConsentError>> {
        let done: Result<_, Fault> = self.lift(tx, admitted, &request).await;
        done.map_err(refusal)
    }

    async fn list_holds(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListHolds>,
        request: ListHoldsRequest,
    ) -> Result<ListHoldsResponse, Refusal<ConsentError>> {
        self.holds(ctx, admitted, &request).await.map_err(refusal)
    }

    async fn get_retention_report(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetRetentionReport>,
        request: GetRetentionReportRequest,
    ) -> Result<GetRetentionReportResponse, Refusal<ConsentError>> {
        self.runs(ctx, admitted, &request).await.map_err(refusal)
    }

    async fn preview_deletion(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PreviewDeletion>,
        request: PreviewDeletionRequest,
    ) -> Result<PreviewDeletionResponse, Refusal<ConsentError>> {
        self.own(admitted, request.party_id).map_err(refusal)?;
        let found = self.preview(ctx, request.party_id).await;
        found.map_err(refusal)
    }

    async fn confirm_closed(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ConfirmClosed>,
        request: ConfirmClosedRequest,
    ) -> Result<ConfirmClosedResponse, Refusal<ConsentError>> {
        once!(self, tx, admitted, request, ConfirmClosedResponse, {
            let request = self.closed(tx, request.party_id).await?;
            ConfirmClosedResponse { request }
        })
    }

    async fn get_register(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetRegister>,
        request: GetRegisterRequest,
    ) -> Result<GetRegisterResponse, Refusal<ConsentError>> {
        self.register(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn record_incident(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RecordIncident>,
        request: RecordIncidentRequest,
    ) -> Result<RecordIncidentResponse, Refusal<ConsentError>> {
        let done = self.record(tx, admitted, &request).await;
        done.map_err(refusal)
    }

    async fn update_incident(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::UpdateIncident>,
        request: UpdateIncidentRequest,
    ) -> Result<UpdateIncidentResponse, Refusal<ConsentError>> {
        let done = self.change(tx, admitted, &request).await;
        done.map_err(refusal)
    }

    async fn list_affected(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListAffected>,
        request: ListAffectedRequest,
    ) -> Result<ListAffectedResponse, Refusal<ConsentError>> {
        self.affected(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }

    async fn list_incidents(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListIncidents>,
        request: ListIncidentsRequest,
    ) -> Result<ListIncidentsResponse, Refusal<ConsentError>> {
        self.incidents(ctx, admitted, &request)
            .await
            .map_err(refusal)
    }
}
