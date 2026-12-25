// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and its operations. One that is not built yet answers `FeatureDisabled`: its
//! line leaves the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use kit_flow::Boundaries;
use kit_flow::{Boundary, Moment};
use std::sync::{Arc, RwLock};

use aws_lc_rs::hmac;
use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::{At, Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_ids::{Clock, Random};

use crate::fault::{Fault, halt, refusal};
use crate::ports::Ports;
use crate::queries::Fold;
use crate::release::InForce;
use crate::signals::{Observation, observe};
use crate::{
    AddEvidenceRequest, AddEvidenceResponse, AnswerInformationRequestRequest,
    AnswerInformationRequestResponse, ApproveSuspicionReportRequest,
    ApproveSuspicionReportResponse, AssignCaseRequest, AssignCaseResponse,
    CloseInformationRequestRequest, CloseInformationRequestResponse, ConfirmListEntryRequest,
    ConfirmListEntryResponse, DecideCaseRequest, DecideCaseResponse, DecideRequest, DecideResponse,
    EndListEntryRequest, EndListEntryResponse, FindListEntriesRequest, FindListEntriesResponse,
    GetCaseRequest, GetCaseResponse, GetDecisionRequest, GetDecisionResponse,
    GetInformationRequestRequest, GetInformationRequestResponse, GetPartyRatingRequest,
    GetPartyRatingResponse, GetRuleQualityRequest, GetRuleQualityResponse,
    GetSuspicionReportRequest, GetSuspicionReportResponse, KeepAmountRequest, KeepAmountResponse,
    LinkCasesRequest, LinkCasesResponse, ListCasesRequest, ListCasesResponse,
    ListStaffLinksRequest, ListStaffLinksResponse, ListSuspicionReportsRequest,
    ListSuspicionReportsResponse, OpenCaseRequest, OpenCaseResponse, PutListEntryRequest,
    PutListEntryResponse, PutStaffLinkRequest, PutStaffLinkResponse, ReceiveListUpdateRequest,
    ReceiveListUpdateResponse, ReceiveScreeningResultRequest, ReceiveScreeningResultResponse,
    RecordWarningAnswerRequest, RecordWarningAnswerResponse, ReleaseAmountRequest,
    ReleaseAmountResponse, RequestInformationRequest, RequestInformationResponse,
    ReturnCaseRequest, ReturnCaseResponse, RiskApi, RiskError, ScreenRequest, ScreenResponse,
    SetProtectionRequest, SetProtectionResponse, SetRatingRequest, SetRatingResponse,
    StartSilentRunRequest, StartSilentRunResponse, StopSilentRunRequest, StopSilentRunResponse,
    TrialRulesRequest, TrialRulesResponse, op,
};

/// The module on its database.
pub struct RiskModule {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) ports: Arc<dyn Ports>,
    pub(crate) hash: hmac::Key,
    pub(crate) boundaries: Boundaries,
    missed: AtomicU64,
    pub(crate) current: RwLock<Option<Arc<InForce>>>,
}

impl RiskModule {
    /// A module with its clock, its source of random bytes, the parts around it and the key
    /// with which account numbers on lists are hashed.
    #[must_use]
    pub fn new(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        ports: Arc<dyn Ports>,
        hash_key: &[u8; 32],
    ) -> Self {
        let hash = hmac::Key::new(hmac::HMAC_SHA256, hash_key);
        Self {
            clock,
            random,
            ports,
            hash,
            missed: AtomicU64::new(0),
            current: RwLock::new(None),
            boundaries: Boundaries::default(),
        }
    }

    /// Tells this register of each step boundary from now on (`VER-050`).
    pub fn watched_by(&mut self, boundaries: Boundaries) {
        self.boundaries = boundaries;
    }

    /// How many decisions were not ready in time or failed, since the start (`RSK-002`).
    #[must_use]
    pub fn missed_decisions(&self) -> u64 {
        self.missed.load(Ordering::Relaxed)
    }

    /// Takes in what another module told, in the transaction of the caller.
    ///
    /// # Errors
    /// `WLT-0002` for an unknown signal, and an unavailable database.
    pub async fn observe(
        &self,
        tx: &mut Tx<'_>,
        seen: Observation<'_>,
    ) -> Result<(), Refusal<RiskError>> {
        observe(tx, seen).await.map_err(refusal)
    }

    /// Moves up to `limit` entries before this moment into the buckets; returns how many.
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn fold(
        &self,
        ctx: &mut Context,
        before: kit_ids::Instant,
        limit: i32,
    ) -> Result<i64, Refusal<RiskError>> {
        let zone = self.ports.settings().zone_offset_seconds;
        self.boundaries
            .step_boundary(Boundary::new("risk.module", "fold 1", Moment::BeforeChange));
        let done = ctx.transaction_boxed(Cause::operation("risk.FoldSignals"), |tx| {
            Box::pin(async move {
                let row = tx.optional::<Fold>((At(before), zone, limit)).await?;
                Ok::<_, Fault>(row.map_or(0, |r| r.0))
            })
        });
        done.await.map_err(refusal)
    }

    /// Answers within the deadline or not at all (`RSK-001`, `RSK-002`). Nothing is kept
    /// of "no decision", so the same key may be asked again.
    async fn in_time(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Decide>,
        request: DecideRequest,
    ) -> Result<DecideResponse, Halt<RiskError>> {
        let limit = Duration::from_millis(self.ports.settings().decision_deadline_ms);
        let answer = tokio::time::timeout(limit, self.decide_act(ctx, admitted, request)).await;
        let late = Fault::Own(RiskError::DecisionNotAvailable);
        match answer.unwrap_or(Err(late)) {
            Ok(answer) => Ok(answer),
            Err(fault @ Fault::General(_)) => Err(halt(fault)),
            Err(fault) => {
                self.missed.fetch_add(1, Ordering::Relaxed);
                Err(halt(fault))
            }
        }
    }
}

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<RiskError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled))
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<RiskError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled))
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<RiskError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl RiskApi for RiskModule {
            type Store = DbStore;

            async fn decide(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::Decide>,
                request: DecideRequest,
            ) -> Result<DecideResponse, Halt<RiskError>> {
                self.in_time(ctx, admitted, request).await
            }
            async fn set_protection(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::SetProtection>,
                request: SetProtectionRequest,
            ) -> Result<SetProtectionResponse, Refusal<RiskError>> {
                self.protect(tx, admitted, request).await.map_err(refusal)
            }
            async fn record_warning_answer(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::RecordWarningAnswer>,
                request: RecordWarningAnswerRequest,
            ) -> Result<RecordWarningAnswerResponse, Refusal<RiskError>> {
                self.warned(tx, admitted, request).await.map_err(refusal)
            }
            async fn get_decision(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::GetDecision>,
                request: GetDecisionRequest,
            ) -> Result<GetDecisionResponse, Refusal<RiskError>> {
                self.decision(ctx, admitted, request).await.map_err(refusal)
            }
            async fn put_list_entry(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::PutListEntry>,
                request: PutListEntryRequest,
            ) -> Result<PutListEntryResponse, Refusal<RiskError>> {
                self.put_entry(tx, admitted, request).await.map_err(refusal)
            }
            async fn confirm_list_entry(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::ConfirmListEntry>,
                request: ConfirmListEntryRequest,
            ) -> Result<ConfirmListEntryResponse, Refusal<RiskError>> {
                self.confirm_entry(tx, admitted, request).await.map_err(refusal)
            }
            async fn end_list_entry(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::EndListEntry>,
                request: EndListEntryRequest,
            ) -> Result<EndListEntryResponse, Refusal<RiskError>> {
                self.end_entry(tx, admitted, request).await.map_err(refusal)
            }
            async fn find_list_entries(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::FindListEntries>,
                request: FindListEntriesRequest,
            ) -> Result<FindListEntriesResponse, Refusal<RiskError>> {
                self.find_entries(ctx, admitted, request).await.map_err(refusal)
            }

            async fn trial_rules(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::TrialRules>,
                request: TrialRulesRequest,
            ) -> Result<TrialRulesResponse, Halt<RiskError>> {
                let done = self.trial(ctx, admitted, request).await;
                done.map_err(|f| refusal(f).into())
            }
            async fn start_silent_run(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::StartSilentRun>,
                request: StartSilentRunRequest,
            ) -> Result<StartSilentRunResponse, Refusal<RiskError>> {
                self.start_run(tx, admitted, request).await.map_err(refusal)
            }
            async fn stop_silent_run(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::StopSilentRun>,
                request: StopSilentRunRequest,
            ) -> Result<StopSilentRunResponse, Halt<RiskError>> {
                let done = self.stop_run(ctx, admitted, request).await;
                done.map_err(|f| refusal(f).into())
            }

            async fn screen(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::Screen>,
                request: ScreenRequest,
            ) -> Result<ScreenResponse, Halt<RiskError>> {
                let done = self.screen_now(ctx, admitted, request).await;
                done.map_err(|f| refusal(f).into())
            }
            async fn assign_case(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::AssignCase>,
                request: AssignCaseRequest,
            ) -> Result<AssignCaseResponse, Refusal<RiskError>> {
                self.assign(tx, admitted, request).await.map_err(refusal)
            }
            async fn decide_case(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::DecideCase>,
                request: DecideCaseRequest,
            ) -> Result<DecideCaseResponse, Refusal<RiskError>> {
                self.decide_case_now(tx, admitted, request).await.map_err(refusal)
            }
            async fn receive_list_update(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::ReceiveListUpdate>,
                request: ReceiveListUpdateRequest,
            ) -> Result<ReceiveListUpdateResponse, Refusal<RiskError>> {
                self.list_update(tx, admitted, request).await.map_err(refusal)
            }
            async fn receive_screening_result(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::ReceiveScreeningResult>,
                request: ReceiveScreeningResultRequest,
            ) -> Result<ReceiveScreeningResultResponse, Refusal<RiskError>> {
                self.late_result(tx, admitted, request).await.map_err(refusal)
            }

            async fn get_party_rating(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::GetPartyRating>,
                request: GetPartyRatingRequest,
            ) -> Result<GetPartyRatingResponse, Refusal<RiskError>> {
                self.party_rating(ctx, admitted, request).await.map_err(refusal)
            }
            async fn set_rating(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::SetRating>,
                request: SetRatingRequest,
            ) -> Result<SetRatingResponse, Refusal<RiskError>> {
                self.set_party_rating(tx, admitted, request).await.map_err(refusal)
            }
            async fn approve_suspicion_report(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::ApproveSuspicionReport>,
                request: ApproveSuspicionReportRequest,
            ) -> Result<ApproveSuspicionReportResponse, Refusal<RiskError>> {
                self.approve_report(tx, admitted, request).await.map_err(refusal)
            }
            async fn get_suspicion_report(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::GetSuspicionReport>,
                request: GetSuspicionReportRequest,
            ) -> Result<GetSuspicionReportResponse, Refusal<RiskError>> {
                self.suspicion_report(tx, admitted, request).await.map_err(refusal)
            }
            async fn list_suspicion_reports(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::ListSuspicionReports>,
                request: ListSuspicionReportsRequest,
            ) -> Result<ListSuspicionReportsResponse, Refusal<RiskError>> {
                self.suspicion_reports(ctx, admitted, request).await.map_err(refusal)
            }

            async fn open_case(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::OpenCase>,
                request: OpenCaseRequest,
            ) -> Result<OpenCaseResponse, Refusal<RiskError>> {
                self.open_case_now(tx, admitted, request).await.map_err(refusal)
            }
            async fn list_cases(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::ListCases>,
                request: ListCasesRequest,
            ) -> Result<ListCasesResponse, Refusal<RiskError>> {
                self.list(ctx, admitted, request).await.map_err(refusal)
            }
            async fn get_case(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::GetCase>,
                request: GetCaseRequest,
            ) -> Result<GetCaseResponse, Refusal<RiskError>> {
                self.case_of_id(ctx, admitted, request).await.map_err(refusal)
            }
            async fn return_case(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::ReturnCase>,
                request: ReturnCaseRequest,
            ) -> Result<ReturnCaseResponse, Refusal<RiskError>> {
                self.return_case_now(tx, admitted, request).await.map_err(refusal)
            }
            async fn link_cases(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::LinkCases>,
                request: LinkCasesRequest,
            ) -> Result<LinkCasesResponse, Refusal<RiskError>> {
                self.link(tx, admitted, request).await.map_err(refusal)
            }
            async fn add_evidence(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::AddEvidence>,
                request: AddEvidenceRequest,
            ) -> Result<AddEvidenceResponse, Refusal<RiskError>> {
                self.add_to_case(tx, admitted, request).await.map_err(refusal)
            }
            async fn put_staff_link(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::PutStaffLink>,
                request: PutStaffLinkRequest,
            ) -> Result<PutStaffLinkResponse, Refusal<RiskError>> {
                self.put_link(tx, admitted, request).await.map_err(refusal)
            }
            async fn list_staff_links(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::ListStaffLinks>,
                request: ListStaffLinksRequest,
            ) -> Result<ListStaffLinksResponse, Refusal<RiskError>> {
                self.links(ctx, admitted, request).await.map_err(refusal)
            }

            async fn keep_amount(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::KeepAmount>,
                request: KeepAmountRequest,
            ) -> Result<KeepAmountResponse, Halt<RiskError>> {
                let done = self.keep(ctx, admitted, request).await;
                done.map_err(|e| refusal(e).into())
            }
            async fn release_amount(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::ReleaseAmount>,
                request: ReleaseAmountRequest,
            ) -> Result<ReleaseAmountResponse, Halt<RiskError>> {
                let done = self.release_kept(ctx, admitted, request).await;
                done.map_err(|e| refusal(e).into())
            }
            async fn request_information(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::RequestInformation>,
                request: RequestInformationRequest,
            ) -> Result<RequestInformationResponse, Refusal<RiskError>> {
                self.ask_information(tx, admitted, request).await.map_err(refusal)
            }
            async fn close_information_request(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::CloseInformationRequest>,
                request: CloseInformationRequestRequest,
            ) -> Result<CloseInformationRequestResponse, Refusal<RiskError>> {
                self.close_request(tx, admitted, request).await.map_err(refusal)
            }
            async fn get_information_request(
                &self,
                ctx: &mut Context,
                admitted: &Admitted<op::GetInformationRequest>,
                request: GetInformationRequestRequest,
            ) -> Result<GetInformationRequestResponse, Refusal<RiskError>> {
                self.request_view(ctx, admitted, request).await.map_err(refusal)
            }
            async fn answer_information_request(
                &self,
                tx: &mut <DbStore as Store>::Transaction<'_>,
                admitted: &Admitted<op::AnswerInformationRequest>,
                request: AnswerInformationRequestRequest,
            ) -> Result<AnswerInformationRequestResponse, Refusal<RiskError>> {
                self.answer_request(tx, admitted, request).await.map_err(refusal)
            }

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    reads get_rule_quality(op::GetRuleQuality, GetRuleQualityRequest) -> GetRuleQualityResponse;
}
