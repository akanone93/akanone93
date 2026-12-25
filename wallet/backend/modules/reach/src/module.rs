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
use crate::window::{self, Portfolio};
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
    pub(crate) portfolio: Arc<dyn Portfolio>,
}

impl ReachModule {
    /// The module with the settings of its cell and what knows the products of a person.
    #[must_use]
    pub fn new(configuration: Arc<dyn Configuration>, portfolio: Arc<dyn Portfolio>) -> Self {
        Self {
            configuration,
            portfolio,
        }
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

    async fn check_merchant_category(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::CheckMerchantCategory>,
        request: CheckMerchantCategoryRequest,
    ) -> Result<CheckMerchantCategoryResponse, Refusal<ReachError>> {
        self.merchant_category(ctx, request).await
    }

    async fn get_window_offer(
        &self,
        _: &mut Context,
        _: &Admitted<op::GetWindowOffer>,
        _: GetWindowOfferRequest,
    ) -> Result<GetWindowOfferResponse, Refusal<ReachError>> {
        self.window_offer()
    }

    async fn switch_window(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SwitchWindow>,
        request: SwitchWindowRequest,
    ) -> Result<SwitchWindowResponse, Refusal<ReachError>> {
        window::switch(self, tx, admitted, request).await
    }

    async fn leave_window(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::LeaveWindow>,
        request: LeaveWindowRequest,
    ) -> Result<LeaveWindowResponse, Refusal<ReachError>> {
        window::leave(self, tx, admitted, request).await
    }

    async fn get_board_report(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetBoardReport>,
        request: GetBoardReportRequest,
    ) -> Result<GetBoardReportResponse, Refusal<ReachError>> {
        self.board_report(ctx, request).await
    }

    unbuilt!(reads get_access_measures(op::GetAccessMeasures, GetAccessMeasuresRequest)
        -> GetAccessMeasuresResponse);
}
