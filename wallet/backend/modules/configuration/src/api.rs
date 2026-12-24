// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module as [`ConfigApi`].

use core::future::{Future, ready};

use kit_contract::{Admitted, DbStore, Halt, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;

use crate::module::{Configuration, database, row};
use crate::queries::Version;
use crate::{
    ActivateRequest, ActivateResponse, AnnounceMaintenanceRequest, AnnounceMaintenanceResponse,
    CompareFilesRequest, CompareFilesResponse, ConfigApi, ConfigError, EndMaintenanceRequest,
    EndMaintenanceResponse, ExportRequest, ExportResponse, GetBrandRequest, GetBrandResponse,
    GetCapabilitiesRequest, GetCapabilitiesResponse, GetEffectiveRequest, GetEffectiveResponse,
    GetInstitutionRequest, GetInstitutionResponse, GetSnapshotRequest, GetSnapshotResponse,
    GetVersionRequest, GetVersionResponse, ImportRequest, ImportResponse, ListVersionsRequest,
    ListVersionsResponse, PromoteRequest, PromoteResponse, PutDraftRequest, PutDraftResponse,
    PutTrialRequest, PutTrialResponse, RollbackRequest, RollbackResponse, SetFeatureRequest,
    SetFeatureResponse, SetInstitutionStatusRequest, SetInstitutionStatusResponse, SubmitRequest,
    SubmitResponse, ValidateRequest, ValidateResponse, WatchSnapshotsRequest,
    WatchSnapshotsResponse, WithdrawRequest, WithdrawResponse, op,
};

impl ConfigApi for Configuration {
    type Store = DbStore;
    async fn put_draft(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PutDraft>,
        request: PutDraftRequest,
    ) -> Result<PutDraftResponse, Refusal<ConfigError>> {
        self.draft(tx, admitted, request).await
    }

    async fn validate(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        _: &Admitted<op::Validate>,
        request: ValidateRequest,
    ) -> Result<ValidateResponse, Refusal<ConfigError>> {
        self.check(tx, request).await
    }

    async fn get_version(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetVersion>,
        request: GetVersionRequest,
    ) -> Result<GetVersionResponse, Refusal<ConfigError>> {
        let wanted = row(request.id);
        let found = ctx
            .read_boxed(move |rx| Box::pin(rx.optional::<Version>((wanted,))))
            .await
            .map_err(database)?;
        let (version, document) = self.versioned(wanted, found.ok_or(GeneralError::NotFound)?)?;
        Ok(GetVersionResponse {
            version: Some(version),
            document: Some(document),
            release: None,
        })
    }

    async fn list_versions(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListVersions>,
        request: ListVersionsRequest,
    ) -> Result<ListVersionsResponse, Refusal<ConfigError>> {
        self.page(ctx, request).await
    }

    async fn withdraw(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::Withdraw>,
        request: WithdrawRequest,
    ) -> Result<WithdrawResponse, Halt<ConfigError>> {
        self.give_up(ctx, request).await
    }

    async fn put_trial(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PutTrial>,
        request: PutTrialRequest,
    ) -> Result<PutTrialResponse, Refusal<ConfigError>> {
        self.trial(tx, admitted, request).await
    }

    async fn activate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Activate>,
        request: ActivateRequest,
    ) -> Result<ActivateResponse, Halt<ConfigError>> {
        self.schedule(ctx, admitted, request).await
    }

    async fn submit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Submit>,
        request: SubmitRequest,
    ) -> Result<SubmitResponse, Halt<ConfigError>> {
        self.propose(ctx, admitted, request).await
    }

    async fn set_feature(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetFeature>,
        request: SetFeatureRequest,
    ) -> Result<SetFeatureResponse, Halt<ConfigError>> {
        self.switch(ctx, admitted, request).await
    }

    async fn get_snapshot(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetSnapshot>,
        request: GetSnapshotRequest,
    ) -> Result<GetSnapshotResponse, Refusal<ConfigError>> {
        self.snapshot(ctx, request).await
    }

    async fn watch_snapshots(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::WatchSnapshots>,
        request: WatchSnapshotsRequest,
    ) -> Result<WatchSnapshotsResponse, Refusal<ConfigError>> {
        self.watched(ctx, request).await
    }

    async fn export(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::Export>,
        request: ExportRequest,
    ) -> Result<ExportResponse, Refusal<ConfigError>> {
        self.export_files(ctx, request).await
    }

    async fn compare_files(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::CompareFiles>,
        request: CompareFilesRequest,
    ) -> Result<CompareFilesResponse, Refusal<ConfigError>> {
        self.compare(ctx, request).await
    }

    async fn import(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::Import>,
        request: ImportRequest,
    ) -> Result<ImportResponse, Refusal<ConfigError>> {
        self.import_files(tx, admitted, request).await
    }

    async fn promote(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Promote>,
        request: PromoteRequest,
    ) -> Result<PromoteResponse, Halt<ConfigError>> {
        self.promote_package(ctx, admitted, request).await
    }

    async fn rollback(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Rollback>,
        request: RollbackRequest,
    ) -> Result<RollbackResponse, Halt<ConfigError>> {
        self.roll_back(ctx, admitted, request).await
    }

    fn get_capabilities(
        &self,
        _: &mut Context,
        admitted: &Admitted<op::GetCapabilities>,
        request: GetCapabilitiesRequest,
    ) -> impl Future<Output = Result<GetCapabilitiesResponse, Refusal<ConfigError>>> + Send {
        ready(self.capabilities(admitted, &request))
    }

    fn get_brand(
        &self,
        _: &mut Context,
        _: &Admitted<op::GetBrand>,
        request: GetBrandRequest,
    ) -> impl Future<Output = Result<GetBrandResponse, Refusal<ConfigError>>> + Send {
        ready(self.brand_of(&request))
    }

    fn get_effective(
        &self,
        _: &mut Context,
        _: &Admitted<op::GetEffective>,
        request: GetEffectiveRequest,
    ) -> impl Future<Output = Result<GetEffectiveResponse, Refusal<ConfigError>>> + Send {
        ready(self.value(&request))
    }

    async fn set_institution_status(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetInstitutionStatus>,
        request: SetInstitutionStatusRequest,
    ) -> Result<SetInstitutionStatusResponse, Halt<ConfigError>> {
        self.set_status(ctx, admitted, request).await
    }

    async fn announce_maintenance(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::AnnounceMaintenance>,
        request: AnnounceMaintenanceRequest,
    ) -> Result<AnnounceMaintenanceResponse, Refusal<ConfigError>> {
        self.announce(tx, admitted, request).await
    }

    async fn end_maintenance(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::EndMaintenance>,
        request: EndMaintenanceRequest,
    ) -> Result<EndMaintenanceResponse, Refusal<ConfigError>> {
        self.end(tx, admitted, request).await
    }

    async fn get_institution(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetInstitution>,
        _: GetInstitutionRequest,
    ) -> Result<GetInstitutionResponse, Refusal<ConfigError>> {
        self.get_all(ctx).await
    }
}
