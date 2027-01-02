// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations.

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::Context;
use kit_flow::Boundaries;
use kit_ids::{Clock, Random};

use std::sync::Arc;

use crate::fault::{halt, refusal};
use crate::ports::{Environments, Ports, Settings};
use crate::secrets::Keys;
use crate::{decisions, runs, waves};

use crate::{
    AcceptRunRequest, AcceptRunResponse, AdvanceWaveRequest, AdvanceWaveResponse,
    ApproveRunRequest, ApproveRunResponse, ChangeModeRequest, ChangeModeResponse, CheckRunRequest,
    CheckRunResponse, ConfirmDeletionRequest, ConfirmDeletionResponse, DecideMatchRequest,
    DecideMatchResponse, GetErrorFileRequest, GetErrorFileResponse, GetLaunchListRequest,
    GetLaunchListResponse, GetQualityReportRequest, GetQualityReportResponse, GetRunRequest,
    GetRunResponse, GetWaveRequest, GetWaveResponse, GoBackRequest, GoBackResponse,
    LinkPartyRequest, LinkPartyResponse, ListMatchesRequest, ListMatchesResponse, ListRunsRequest,
    ListRunsResponse, ListWavesRequest, ListWavesResponse, MigrationApi, MigrationError,
    PauseRunRequest, PauseRunResponse, PlanWaveRequest, PlanWaveResponse, ResolveOldCodeRequest,
    ResolveOldCodeResponse, ResumeRolloutRequest, ResumeRolloutResponse, ResumeRunRequest,
    ResumeRunResponse, RollbackRunRequest, RollbackRunResponse, SignLaunchPointRequest,
    SignLaunchPointResponse, SignOpeningBalancesRequest, SignOpeningBalancesResponse,
    StartFullExportRequest, StartFullExportResponse, StartRunRequest, StartRunResponse,
    StartSwitchRequest, StartSwitchResponse, StartTrialRequest, StartTrialResponse,
    StopRolloutRequest, StopRolloutResponse, UploadFileRequest, UploadFileResponse, op,
};

/// The module over its database.
pub struct MigrationModule {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) keys: Keys,
    pub(crate) settings: Arc<dyn Settings>,
    pub(crate) environments: Environments,
    pub(crate) ports: Ports,
    /// Where the program can stop; a test is told of each place (`VER-050`).
    pub(crate) boundaries: Boundaries,
}

impl core::fmt::Debug for MigrationModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("MigrationModule(..)")
    }
}

impl MigrationModule {
    /// The module with the owners of each environment.
    pub fn new(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        keys: Keys,
        settings: Arc<dyn Settings>,
        environments: Environments,
        ports: Ports,
    ) -> Self {
        Self {
            clock,
            random,
            keys,
            settings,
            environments: environments.apart(),
            ports,
            boundaries: Boundaries::default(),
        }
    }

    /// Tells this register of each step boundary from now on.
    pub fn watched_by(&mut self, boundaries: Boundaries) {
        self.boundaries = boundaries;
    }
}

impl MigrationApi for MigrationModule {
    type Store = DbStore;

    async fn start_run(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::StartRun>,
        request: StartRunRequest,
    ) -> Result<StartRunResponse, Refusal<MigrationError>> {
        self.start(tx, admitted, request).await.map_err(refusal)
    }

    async fn upload_file(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UploadFile>,
        request: UploadFileRequest,
    ) -> Result<UploadFileResponse, Halt<MigrationError>> {
        let run = request.run_id.to_string();
        self.upload(ctx, admitted, request)
            .await
            .map_err(|f| halt(f, &run))
    }

    async fn check_run(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CheckRun>,
        request: CheckRunRequest,
    ) -> Result<CheckRunResponse, Halt<MigrationError>> {
        let run = request.run_id.to_string();
        self.check(ctx, admitted, request)
            .await
            .map_err(|f| halt(f, &run))
    }

    async fn start_trial(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartTrial>,
        request: StartTrialRequest,
    ) -> Result<StartTrialResponse, Halt<MigrationError>> {
        let run = request.run_id.to_string();
        self.trial(ctx, admitted, request)
            .await
            .map_err(|f| halt(f, &run))
    }

    async fn approve_run(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ApproveRun>,
        request: ApproveRunRequest,
    ) -> Result<ApproveRunResponse, Refusal<MigrationError>> {
        self.approve(tx, admitted, request).await.map_err(refusal)
    }

    async fn list_runs(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListRuns>,
        request: ListRunsRequest,
    ) -> Result<ListRunsResponse, Refusal<MigrationError>> {
        runs::list(ctx, request).await.map_err(refusal)
    }

    async fn pause_run(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PauseRun>,
        request: PauseRunRequest,
    ) -> Result<PauseRunResponse, Refusal<MigrationError>> {
        self.pause(tx, admitted, request).await.map_err(refusal)
    }

    async fn resume_run(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ResumeRun>,
        request: ResumeRunRequest,
    ) -> Result<ResumeRunResponse, Refusal<MigrationError>> {
        self.go_on(tx, admitted, request).await.map_err(refusal)
    }

    async fn rollback_run(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RollbackRun>,
        request: RollbackRunRequest,
    ) -> Result<RollbackRunResponse, Halt<MigrationError>> {
        let run = request.run_id.to_string();
        self.rollback(ctx, admitted, request)
            .await
            .map_err(|f| halt(f, &run))
    }

    async fn get_run(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetRun>,
        request: GetRunRequest,
    ) -> Result<GetRunResponse, Refusal<MigrationError>> {
        let run = runs::get(ctx, request.run_id).await.map_err(refusal)?;
        Ok(GetRunResponse { run })
    }

    async fn get_error_file(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetErrorFile>,
        request: GetErrorFileRequest,
    ) -> Result<GetErrorFileResponse, Refusal<MigrationError>> {
        runs::error_file(ctx, request).await.map_err(refusal)
    }

    async fn get_quality_report(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetQualityReport>,
        request: GetQualityReportRequest,
    ) -> Result<GetQualityReportResponse, Refusal<MigrationError>> {
        runs::quality(ctx, request).await.map_err(refusal)
    }

    async fn list_matches(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListMatches>,
        request: ListMatchesRequest,
    ) -> Result<ListMatchesResponse, Refusal<MigrationError>> {
        decisions::list(ctx, request).await.map_err(refusal)
    }

    async fn link_party(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::LinkParty>,
        request: LinkPartyRequest,
    ) -> Result<LinkPartyResponse, Refusal<MigrationError>> {
        self.link(tx, admitted, request).await.map_err(refusal)
    }

    async fn decide_match(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::DecideMatch>,
        request: DecideMatchRequest,
    ) -> Result<DecideMatchResponse, Refusal<MigrationError>> {
        self.decide(tx, admitted, request).await.map_err(refusal)
    }

    async fn sign_opening_balances(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SignOpeningBalances>,
        request: SignOpeningBalancesRequest,
    ) -> Result<SignOpeningBalancesResponse, Refusal<MigrationError>> {
        self.sign(tx, admitted, request).await.map_err(refusal)
    }

    async fn accept_run(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AcceptRun>,
        request: AcceptRunRequest,
    ) -> Result<AcceptRunResponse, Refusal<MigrationError>> {
        self.accept(tx, admitted, request).await.map_err(refusal)
    }

    async fn resolve_old_code(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ResolveOldCode>,
        request: ResolveOldCodeRequest,
    ) -> Result<ResolveOldCodeResponse, Refusal<MigrationError>> {
        self.old_code(ctx, request).await.map_err(refusal)
    }

    async fn start_switch(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartSwitch>,
        request: StartSwitchRequest,
    ) -> Result<StartSwitchResponse, Halt<MigrationError>> {
        let party = request.party_id.to_string();
        self.switch(ctx, admitted, request)
            .await
            .map_err(|f| halt(f, &party))
    }

    async fn go_back(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GoBack>,
        request: GoBackRequest,
    ) -> Result<GoBackResponse, Halt<MigrationError>> {
        let party = request.party_id.to_string();
        self.back(ctx, admitted, request)
            .await
            .map_err(|f| halt(f, &party))
    }

    async fn list_waves(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListWaves>,
        request: ListWavesRequest,
    ) -> Result<ListWavesResponse, Refusal<MigrationError>> {
        waves::list(ctx, request).await.map_err(refusal)
    }

    async fn get_wave(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetWave>,
        request: GetWaveRequest,
    ) -> Result<GetWaveResponse, Refusal<MigrationError>> {
        waves::get(ctx, request).await.map_err(refusal)
    }

    async fn get_launch_list(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetLaunchList>,
        request: GetLaunchListRequest,
    ) -> Result<GetLaunchListResponse, Refusal<MigrationError>> {
        self.launch_list(ctx, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn sign_launch_point(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SignLaunchPoint>,
        request: SignLaunchPointRequest,
    ) -> Result<SignLaunchPointResponse, Refusal<MigrationError>> {
        self.sign_point(tx, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn plan_wave(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PlanWave>,
        request: PlanWaveRequest,
    ) -> Result<PlanWaveResponse, Refusal<MigrationError>> {
        self.plan(tx, admitted, request).await.map_err(refusal)
    }

    async fn advance_wave(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AdvanceWave>,
        request: AdvanceWaveRequest,
    ) -> Result<AdvanceWaveResponse, Refusal<MigrationError>> {
        self.advance(tx, admitted, request).await.map_err(refusal)
    }

    async fn resume_rollout(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ResumeRollout>,
        request: ResumeRolloutRequest,
    ) -> Result<ResumeRolloutResponse, Refusal<MigrationError>> {
        self.resume_waves(tx, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn stop_rollout(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::StopRollout>,
        request: StopRolloutRequest,
    ) -> Result<StopRolloutResponse, Refusal<MigrationError>> {
        self.stop_waves(tx, admitted, request)
            .await
            .map_err(refusal)
    }

    async fn start_full_export(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartFullExport>,
        request: StartFullExportRequest,
    ) -> Result<StartFullExportResponse, Halt<MigrationError>> {
        let export = admitted.key().map_or_else(String::new, ToString::to_string);
        let done = self.start_export(ctx, admitted, request).await;
        done.map_err(|f| halt(f, &export))
    }

    async fn change_mode(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ChangeMode>,
        request: ChangeModeRequest,
    ) -> Result<ChangeModeResponse, Halt<MigrationError>> {
        let run = request.run_id.to_string();
        let done = self.sign_mode(ctx, admitted, request).await;
        done.map_err(|f| halt(f, &run))
    }

    async fn confirm_deletion(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ConfirmDeletion>,
        request: ConfirmDeletionRequest,
    ) -> Result<ConfirmDeletionResponse, Halt<MigrationError>> {
        let export = request.export_id.to_string();
        let done = self.confirm(ctx, admitted, request).await;
        done.map_err(|f| halt(f, &export))
    }
}
