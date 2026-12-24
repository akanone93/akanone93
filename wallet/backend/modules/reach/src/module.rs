// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`: its line leaves
//! the list when its function is written.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the unbuilt operations await nothing"
)]

use kit_contract::{Admitted, DbStore, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;

use crate::{
    CheckMerchantCategoryRequest, CheckMerchantCategoryResponse, CheckUssdAccessRequest,
    CheckUssdAccessResponse, GetAccessMeasuresRequest, GetAccessMeasuresResponse,
    GetBoardReportRequest, GetBoardReportResponse, GetLanguagesRequest, GetLanguagesResponse,
    GetPreferencesRequest, GetPreferencesResponse, GetWindowOfferRequest, GetWindowOfferResponse,
    LeaveWindowRequest, LeaveWindowResponse, ReachApi, ReachError, SetPreferencesRequest,
    SetPreferencesResponse, SwitchWindowRequest, SwitchWindowResponse, op,
};

/// The module over its database.
#[derive(Debug, Default)]
pub struct ReachModule;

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

macro_rules! operations {
    ($($effect:ident $method:ident($op:ty, $request:ty) -> $answer:ty;)+) => {
        impl ReachApi for ReachModule {
            type Store = DbStore;

            $(unbuilt!($effect $method($op, $request) -> $answer);)+
        }
    };
}

operations! {
    reads get_languages(op::GetLanguages, GetLanguagesRequest) -> GetLanguagesResponse;
    reads get_preferences(op::GetPreferences, GetPreferencesRequest) -> GetPreferencesResponse;
    writes set_preferences(op::SetPreferences, SetPreferencesRequest) -> SetPreferencesResponse;
    reads check_ussd_access(op::CheckUssdAccess, CheckUssdAccessRequest) -> CheckUssdAccessResponse;
    reads check_merchant_category(op::CheckMerchantCategory, CheckMerchantCategoryRequest) -> CheckMerchantCategoryResponse;
    reads get_window_offer(op::GetWindowOffer, GetWindowOfferRequest) -> GetWindowOfferResponse;
    writes switch_window(op::SwitchWindow, SwitchWindowRequest) -> SwitchWindowResponse;
    writes leave_window(op::LeaveWindow, LeaveWindowRequest) -> LeaveWindowResponse;
    reads get_board_report(op::GetBoardReport, GetBoardReportRequest) -> GetBoardReportResponse;
    reads get_access_measures(op::GetAccessMeasures, GetAccessMeasuresRequest) -> GetAccessMeasuresResponse;
}
