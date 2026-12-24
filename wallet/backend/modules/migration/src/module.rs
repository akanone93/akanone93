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
    AcceptRunRequest, AcceptRunResponse, AdvanceWaveRequest, AdvanceWaveResponse,
    ApproveRunRequest, ApproveRunResponse, CheckRunRequest, CheckRunResponse,
    ConfirmDeletionRequest, ConfirmDeletionResponse, DecideMatchRequest, DecideMatchResponse,
    GetErrorFileRequest, GetErrorFileResponse, GetLaunchListRequest, GetLaunchListResponse,
    GetQualityReportRequest, GetQualityReportResponse, GetRunRequest, GetRunResponse,
    GetWaveRequest, GetWaveResponse, GoBackRequest, GoBackResponse, LinkPartyRequest,
    LinkPartyResponse, ListMatchesRequest, ListMatchesResponse, ListRunsRequest, ListRunsResponse,
    ListWavesRequest, ListWavesResponse, MigrationApi, MigrationError, PauseRunRequest,
    PauseRunResponse, PlanWaveRequest, PlanWaveResponse, ResolveOldCodeRequest,
    ResolveOldCodeResponse, ResumeRolloutRequest, ResumeRolloutResponse, ResumeRunRequest,
    ResumeRunResponse, RollbackRunRequest, RollbackRunResponse, SignLaunchPointRequest,
    SignLaunchPointResponse, SignOpeningBalancesRequest, SignOpeningBalancesResponse,
    StartFullExportRequest, StartFullExportResponse, StartRunRequest, StartRunResponse,
    StartSwitchRequest, StartSwitchResponse, StartTrialRequest, StartTrialResponse,
    StopRolloutRequest, StopRolloutResponse, UploadFileRequest, UploadFileResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct MigrationModule;

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<MigrationError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<MigrationError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (acts $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Halt<MigrationError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl MigrationApi for MigrationModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    writes start_run(op::StartRun, StartRunRequest) -> StartRunResponse;
    acts upload_file(op::UploadFile, UploadFileRequest) -> UploadFileResponse;
    acts check_run(op::CheckRun, CheckRunRequest) -> CheckRunResponse;
    acts start_trial(op::StartTrial, StartTrialRequest) -> StartTrialResponse;
    writes approve_run(op::ApproveRun, ApproveRunRequest) -> ApproveRunResponse;
    reads list_runs(op::ListRuns, ListRunsRequest) -> ListRunsResponse;
    reads get_run(op::GetRun, GetRunRequest) -> GetRunResponse;
    reads get_error_file(op::GetErrorFile, GetErrorFileRequest) -> GetErrorFileResponse;
    reads get_quality_report(op::GetQualityReport, GetQualityReportRequest) -> GetQualityReportResponse;
    reads list_matches(op::ListMatches, ListMatchesRequest) -> ListMatchesResponse;
    reads list_waves(op::ListWaves, ListWavesRequest) -> ListWavesResponse;
    reads get_wave(op::GetWave, GetWaveRequest) -> GetWaveResponse;
    reads get_launch_list(op::GetLaunchList, GetLaunchListRequest) -> GetLaunchListResponse;
    writes sign_launch_point(op::SignLaunchPoint, SignLaunchPointRequest) -> SignLaunchPointResponse;
    writes pause_run(op::PauseRun, PauseRunRequest) -> PauseRunResponse;
    writes resume_run(op::ResumeRun, ResumeRunRequest) -> ResumeRunResponse;
    acts rollback_run(op::RollbackRun, RollbackRunRequest) -> RollbackRunResponse;
    writes accept_run(op::AcceptRun, AcceptRunRequest) -> AcceptRunResponse;
    writes sign_opening_balances(op::SignOpeningBalances, SignOpeningBalancesRequest) -> SignOpeningBalancesResponse;
    writes link_party(op::LinkParty, LinkPartyRequest) -> LinkPartyResponse;
    writes decide_match(op::DecideMatch, DecideMatchRequest) -> DecideMatchResponse;
    acts start_switch(op::StartSwitch, StartSwitchRequest) -> StartSwitchResponse;
    acts go_back(op::GoBack, GoBackRequest) -> GoBackResponse;
    reads resolve_old_code(op::ResolveOldCode, ResolveOldCodeRequest) -> ResolveOldCodeResponse;
    writes plan_wave(op::PlanWave, PlanWaveRequest) -> PlanWaveResponse;
    writes advance_wave(op::AdvanceWave, AdvanceWaveRequest) -> AdvanceWaveResponse;
    writes resume_rollout(op::ResumeRollout, ResumeRolloutRequest) -> ResumeRolloutResponse;
    writes stop_rollout(op::StopRollout, StopRolloutRequest) -> StopRolloutResponse;
    acts start_full_export(op::StartFullExport, StartFullExportRequest) -> StartFullExportResponse;
    acts confirm_deletion(op::ConfirmDeletion, ConfirmDeletionRequest) -> ConfirmDeletionResponse;
}
