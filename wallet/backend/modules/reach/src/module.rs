// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`: its line leaves
//! the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use core::fmt;
use std::sync::Arc;

use kit_contract::{Admitted, DbStore, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;

use crate::access::check;
use crate::settings::Configuration;
use crate::{
    CheckMerchantCategoryRequest, CheckMerchantCategoryResponse, CheckUssdAccessRequest,
    CheckUssdAccessResponse, GetAccessMeasuresRequest, GetAccessMeasuresResponse,
    GetBoardReportRequest, GetBoardReportResponse, GetLanguagesRequest, GetLanguagesResponse,
    GetPreferencesRequest, GetPreferencesResponse, GetWindowOfferRequest, GetWindowOfferResponse,
    LeaveWindowRequest, LeaveWindowResponse, ReachApi, ReachError, SetPreferencesRequest,
    SetPreferencesResponse, SwitchWindowRequest, SwitchWindowResponse, op,
};
use crate::{languages, preferences};

/// The module over its database.
pub struct ReachModule {
    pub(crate) configuration: Arc<dyn Configuration>,
}

impl ReachModule {
    /// The module with the settings of its cell.
    #[must_use]
    pub fn new(configuration: Arc<dyn Configuration>) -> Self {
        Self { configuration }
    }
}

impl fmt::Debug for ReachModule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReachModule").finish_non_exhaustive()
    }
}

macro_rules! unbuilt {
    (reads $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut Context,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<ReachError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
    (writes $method:ident($op:ty, $request:ty) -> $answer:ty) => {
        async fn $method(
            &self,
            _: &mut <DbStore as Store>::Transaction<'_>,
            _: &Admitted<$op>,
            _: $request,
        ) -> Result<$answer, Refusal<ReachError>> {
            Err(Refusal::from(GeneralError::FeatureDisabled).into())
        }
    };
}

impl ReachApi for ReachModule {
    type Store = DbStore;

    async fn check_ussd_access(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CheckUssdAccess>,
        request: CheckUssdAccessRequest,
    ) -> Result<CheckUssdAccessResponse, Refusal<ReachError>> {
        check(&self.configuration, ctx, admitted, request).await
    }

    async fn get_languages(
        &self,
        _: &mut Context,
        _: &Admitted<op::GetLanguages>,
        _: GetLanguagesRequest,
    ) -> Result<GetLanguagesResponse, Refusal<ReachError>> {
        languages::answer(&self.configuration)
    }

    async fn get_preferences(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPreferences>,
        _: GetPreferencesRequest,
    ) -> Result<GetPreferencesResponse, Refusal<ReachError>> {
        preferences::get(ctx, admitted).await
    }

    async fn set_preferences(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetPreferences>,
        request: SetPreferencesRequest,
    ) -> Result<SetPreferencesResponse, Refusal<ReachError>> {
        preferences::set(tx, admitted, request).await
    }

    unbuilt!(reads check_merchant_category(op::CheckMerchantCategory, CheckMerchantCategoryRequest)
        -> CheckMerchantCategoryResponse);
    unbuilt!(reads get_window_offer(op::GetWindowOffer, GetWindowOfferRequest)
        -> GetWindowOfferResponse);
    unbuilt!(writes switch_window(op::SwitchWindow, SwitchWindowRequest) -> SwitchWindowResponse);
    unbuilt!(writes leave_window(op::LeaveWindow, LeaveWindowRequest) -> LeaveWindowResponse);
    unbuilt!(reads get_board_report(op::GetBoardReport, GetBoardReportRequest)
        -> GetBoardReportResponse);
    unbuilt!(reads get_access_measures(op::GetAccessMeasures, GetAccessMeasuresRequest)
        -> GetAccessMeasuresResponse);
}
