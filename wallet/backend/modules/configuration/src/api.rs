// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module as [`ConfigApi`]. What a later step builds answers `FeatureDisabled`.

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

const LATER: GeneralError = GeneralError::FeatureDisabled;

/// Operations that are not built yet.
macro_rules! later {
    ($context:ty, $error:ty, $value:expr; $($method:ident($op:ident, $request:ident) -> $answer:ident;)+) => {$(
        fn $method(&self, _: &mut $context, _: &Admitted<op::$op>, _: $request)
            -> impl Future<Output = Result<$answer, $error>> + Send
        {
            ready(Err($value))
        }
    )+};
}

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

    fn get_effective(
        &self,
        _: &mut Context,
        _: &Admitted<op::GetEffective>,
        request: GetEffectiveRequest,
    ) -> impl Future<Output = Result<GetEffectiveResponse, Refusal<ConfigError>>> + Send {
        ready(self.value(&request))
    }

    later! { Context, Refusal<ConfigError>, LATER.into();
        get_capabilities(GetCapabilities, GetCapabilitiesRequest) -> GetCapabilitiesResponse;
        get_brand(GetBrand, GetBrandRequest) -> GetBrandResponse;
        list_versions(ListVersions, ListVersionsRequest) -> ListVersionsResponse;
        export(Export, ExportRequest) -> ExportResponse;
        compare_files(CompareFiles, CompareFilesRequest) -> CompareFilesResponse;
        get_institution(GetInstitution, GetInstitutionRequest) -> GetInstitutionResponse;
        get_snapshot(GetSnapshot, GetSnapshotRequest) -> GetSnapshotResponse;
        watch_snapshots(WatchSnapshots, WatchSnapshotsRequest) -> WatchSnapshotsResponse;
    }
    later! { <DbStore as Store>::Transaction<'_>, Refusal<ConfigError>, LATER.into();
        put_trial(PutTrial, PutTrialRequest) -> PutTrialResponse;
        import(Import, ImportRequest) -> ImportResponse;
        announce_maintenance(AnnounceMaintenance, AnnounceMaintenanceRequest) -> AnnounceMaintenanceResponse;
        end_maintenance(EndMaintenance, EndMaintenanceRequest) -> EndMaintenanceResponse;
    }
    later! { Context, Halt<ConfigError>, Halt::from(Refusal::from(LATER));
        withdraw(Withdraw, WithdrawRequest) -> WithdrawResponse;
        submit(Submit, SubmitRequest) -> SubmitResponse;
        activate(Activate, ActivateRequest) -> ActivateResponse;
        promote(Promote, PromoteRequest) -> PromoteResponse;
        rollback(Rollback, RollbackRequest) -> RollbackResponse;
        set_feature(SetFeature, SetFeatureRequest) -> SetFeatureResponse;
        set_institution_status(SetInstitutionStatus, SetInstitutionStatusRequest) -> SetInstitutionStatusResponse;
    }
}
