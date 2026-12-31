// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations of the interface over the stored part.

use core::fmt;
use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use kit_contract::{Admitted, DbStore, Refusal, Store};
use kit_db::{Context, DbError, Tx};
use kit_errors::GeneralError;
use kit_flow::Boundaries;
use kit_ids::{Clock, PartyId};

use crate::interface::{
    BookCommissionRequest, BookCommissionResponse, CalculateRequest, CalculateResponse,
    CancelLimitRaiseRequest, CancelLimitRaiseResponse, CheckLimitsRequest, CheckLimitsResponse,
    ConfirmLimitsRequest, ConfirmLimitsResponse, ConfirmRateRequest, ConfirmRateResponse,
    EnterRateRequest, EnterRateResponse, GetFeeListRequest, GetFeeListResponse, GetRatesRequest,
    GetRatesResponse, GetRemainingLimitsRequest, GetRemainingLimitsResponse,
    GrantTemporaryLimitRequest, GrantTemporaryLimitResponse, ListRatesRequest, ListRatesResponse,
    PricingApi, PricingEvent, ReleaseLimitsRequest, ReleaseLimitsResponse, ReserveLimitsRequest,
    ReserveLimitsResponse, ReturnLimitsRequest, ReturnLimitsResponse, SetOwnLimitRequest,
    SetOwnLimitResponse, TakeBackCommissionRequest, TakeBackCommissionResponse, TrialRulesRequest,
    TrialRulesResponse, op,
};
use crate::{Documents, Facts, PlaceRules, Places, PricingError, PricingLimits, Surroundings};

/// What the module knows about one customer.
#[derive(Debug, Clone)]
pub struct Customer {
    /// Level, segment and the other facts.
    pub facts: Facts,
    /// The places whose limits apply.
    pub places: Places,
    /// The rules of the home of the customer.
    pub home: PlaceRules,
}

/// What the cell knows: the active snapshot and the reference data. Nothing means unknown,
/// and unknown is refused.
pub trait Cell: Surroundings {
    /// The documents of the active snapshot.
    fn documents(&self) -> Option<Documents>;
    /// Asks what it does not know about a customer yet, before a transaction (`ARC-024`).
    fn learn<'t>(&'t self, _party: PartyId, _purpose: &'t str) -> Learned<'t> {
        Box::pin(core::future::ready(()))
    }
    /// The facts of a customer, as they are known now.
    fn customer(&self, party: PartyId) -> Option<Customer>;
    /// `pricing.limitRaiseDelay` of a customer in milliseconds.
    fn raise_delay(&self, party: PartyId) -> Option<i64>;
    /// `pricing.rateMaxAge` in milliseconds and `pricing.rateMaxJump` in parts per million.
    fn rate_rules(&self) -> Option<(i64, u32)>;
    /// `languages.list`.
    fn languages(&self) -> Option<Vec<String>>;
}

/// Work that the host waits for.
pub type Work<'t> = Pin<Box<dyn Future<Output = Result<(), DbError>> + Send + 't>>;

/// A question that the module waits for; what it found, [`Cell::customer`] tells.
pub type Learned<'t> = Pin<Box<dyn Future<Output = ()> + Send + 't>>;

/// Writes an event of the module into the transaction of its change.
pub trait Outbox: Send + Sync {
    /// Stores the event about its subject.
    fn write<'t>(&'t self, tx: &'t mut Tx<'_>, subject: String, event: PricingEvent) -> Work<'t>;
}

/// The module over its database.
pub struct PricingModule {
    pub(crate) pricing: PricingLimits,
    pub(crate) cell: Arc<dyn Cell>,
    pub(crate) outbox: Arc<dyn Outbox>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) boundaries: Boundaries,
}

impl PricingModule {
    /// The module with this clock, the knowledge of its cell and its outbox.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>, cell: Arc<dyn Cell>, outbox: Arc<dyn Outbox>) -> Self {
        let pricing = PricingLimits::new(Arc::clone(&clock));
        Self {
            pricing,
            cell,
            outbox,
            clock,
            boundaries: Boundaries::default(),
        }
    }

    /// The same module with these boundaries, for the tests of stops.
    #[must_use]
    pub fn with_boundaries(mut self, boundaries: Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }
}

impl fmt::Debug for PricingModule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PricingModule").finish_non_exhaustive()
    }
}

/// The operations that other modules make through the crate itself, not over this interface.
fn not_served<T>() -> Result<T, Refusal<PricingError>> {
    Err(GeneralError::FeatureDisabled.into())
}

impl PricingApi for PricingModule {
    type Store = DbStore;

    #[expect(clippy::unused_async_trait_impl, reason = "served through the crate")]
    async fn calculate(
        &self,
        _: &mut Context,
        _: &Admitted<op::Calculate>,
        _: CalculateRequest,
    ) -> Result<CalculateResponse, Refusal<PricingError>> {
        not_served()
    }

    #[expect(clippy::unused_async_trait_impl, reason = "served through the crate")]
    async fn check_limits(
        &self,
        _: &mut Context,
        _: &Admitted<op::CheckLimits>,
        _: CheckLimitsRequest,
    ) -> Result<CheckLimitsResponse, Refusal<PricingError>> {
        not_served()
    }

    #[expect(clippy::unused_async_trait_impl, reason = "served through the crate")]
    async fn reserve_limits(
        &self,
        _: &mut <DbStore as Store>::Transaction<'_>,
        _: &Admitted<op::ReserveLimits>,
        _: ReserveLimitsRequest,
    ) -> Result<ReserveLimitsResponse, Refusal<PricingError>> {
        not_served()
    }

    #[expect(clippy::unused_async_trait_impl, reason = "served through the crate")]
    async fn confirm_limits(
        &self,
        _: &mut <DbStore as Store>::Transaction<'_>,
        _: &Admitted<op::ConfirmLimits>,
        _: ConfirmLimitsRequest,
    ) -> Result<ConfirmLimitsResponse, Refusal<PricingError>> {
        not_served()
    }

    #[expect(clippy::unused_async_trait_impl, reason = "served through the crate")]
    async fn release_limits(
        &self,
        _: &mut <DbStore as Store>::Transaction<'_>,
        _: &Admitted<op::ReleaseLimits>,
        _: ReleaseLimitsRequest,
    ) -> Result<ReleaseLimitsResponse, Refusal<PricingError>> {
        not_served()
    }

    #[expect(clippy::unused_async_trait_impl, reason = "served through the crate")]
    async fn book_commission(
        &self,
        _: &mut <DbStore as Store>::Transaction<'_>,
        _: &Admitted<op::BookCommission>,
        _: BookCommissionRequest,
    ) -> Result<BookCommissionResponse, Refusal<PricingError>> {
        not_served()
    }

    #[expect(clippy::unused_async_trait_impl, reason = "served through the crate")]
    async fn take_back_commission(
        &self,
        _: &mut <DbStore as Store>::Transaction<'_>,
        _: &Admitted<op::TakeBackCommission>,
        _: TakeBackCommissionRequest,
    ) -> Result<TakeBackCommissionResponse, Refusal<PricingError>> {
        not_served()
    }

    #[expect(clippy::unused_async_trait_impl, reason = "served through the crate")]
    async fn return_limits(
        &self,
        _: &mut <DbStore as Store>::Transaction<'_>,
        _: &Admitted<op::ReturnLimits>,
        _: ReturnLimitsRequest,
    ) -> Result<ReturnLimitsResponse, Refusal<PricingError>> {
        not_served()
    }

    async fn get_remaining_limits(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetRemainingLimits>,
        request: GetRemainingLimitsRequest,
    ) -> Result<GetRemainingLimitsResponse, Refusal<PricingError>> {
        Ok(self.remaining(ctx, admitted, &request).await?)
    }

    #[expect(clippy::unused_async_trait_impl, reason = "it reads no database")]
    async fn get_fee_list(
        &self,
        _: &mut Context,
        _: &Admitted<op::GetFeeList>,
        _: GetFeeListRequest,
    ) -> Result<GetFeeListResponse, Refusal<PricingError>> {
        Ok(self.fee_lists()?)
    }

    async fn get_rates(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetRates>,
        _: GetRatesRequest,
    ) -> Result<GetRatesResponse, Refusal<PricingError>> {
        Ok(self.public_rates(ctx).await?)
    }

    async fn set_own_limit(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetOwnLimit>,
        request: SetOwnLimitRequest,
    ) -> Result<SetOwnLimitResponse, Refusal<PricingError>> {
        Ok(self.own_limit(tx, admitted, &request).await?)
    }

    async fn cancel_limit_raise(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CancelLimitRaise>,
        request: CancelLimitRaiseRequest,
    ) -> Result<CancelLimitRaiseResponse, Refusal<PricingError>> {
        Ok(self.cancel_raise(tx, admitted, &request).await?)
    }

    #[expect(clippy::unused_async_trait_impl, reason = "served through the crate")]
    async fn trial_rules(
        &self,
        _: &mut Context,
        _: &Admitted<op::TrialRules>,
        _: TrialRulesRequest,
    ) -> Result<TrialRulesResponse, Refusal<PricingError>> {
        not_served()
    }

    async fn grant_temporary_limit(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::GrantTemporaryLimit>,
        request: GrantTemporaryLimitRequest,
    ) -> Result<GrantTemporaryLimitResponse, Refusal<PricingError>> {
        Ok(self.grant(tx, admitted, &request).await?)
    }

    async fn list_rates(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListRates>,
        request: ListRatesRequest,
    ) -> Result<ListRatesResponse, Refusal<PricingError>> {
        Ok(self.stored_rates(ctx, &request).await?)
    }

    async fn confirm_rate(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ConfirmRate>,
        request: ConfirmRateRequest,
    ) -> Result<ConfirmRateResponse, Refusal<PricingError>> {
        Ok(self.confirm(tx, admitted, &request).await?)
    }

    async fn enter_rate(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::EnterRate>,
        request: EnterRateRequest,
    ) -> Result<EnterRateResponse, Refusal<PricingError>> {
        Ok(self.enter(tx, admitted, &request).await?)
    }
}
