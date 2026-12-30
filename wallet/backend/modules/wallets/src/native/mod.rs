// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! [`WalletProvider`] in `native` mode. Every change is carried out at most once, in one
//! transaction with its answer: a repeat of a key is answered from the stored answer and
//! reaches neither the checks nor the ledger. A change that is not answered from there passes
//! every check of the present state. A refusal is not stored, so its repeat is checked again.

mod changes;
pub(crate) mod once;
mod prolong;
mod reading;

use core::future::{Future, ready};

use kit_contract::{Admitted, CommitWith, DbStore, Halt, Refusal, Refused};
use kit_db::{Cause, Context, Database, IdempotencyKey};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};

use crate::provider::{
    CaptureHoldRequest, CloseWalletRequest, CloseWalletResponse, FirstPart, FirstThenBook,
    GetPostingRequest, GetPostingResponse, OpenWalletRequest, OpenWalletResponse, PlaceHoldRequest,
    PlaceHoldResponse, PostRequest, ProviderBalanceRequest, ProviderBalanceResponse,
    ProviderEntriesRequest, ProviderEntriesResponse, ProviderPosting, ReleaseHoldRequest,
    ReleaseHoldResponse, ReverseRequest, WalletProvider, op,
};
use crate::{WalletError, Wallets};
use once::{Stop, passed, stop};

/// The wallets as the provider of balances.
#[derive(Clone)]
pub struct NativeProvider {
    wallets: Wallets,
    database: Database,
}

impl NativeProvider {
    /// The provider over these wallets and their database.
    #[must_use]
    pub const fn new(wallets: Wallets, database: Database) -> Self {
        Self { wallets, database }
    }
}

/// What is not offered yet is rejected, never left out silently.
const fn absent() -> GeneralError {
    GeneralError::FeatureDisabled
}

impl WalletProvider for NativeProvider {
    type Store = DbStore;

    fn open_wallet(
        &self,
        _: &mut Context,
        _: &Admitted<op::OpenWallet>,
        _: OpenWalletRequest,
    ) -> impl Future<Output = Result<OpenWalletResponse, Halt<WalletError>>> + Send {
        ready(Err(Halt::Passed(absent().into())))
    }

    fn close_wallet<W: CommitWith<DbStore, CloseWalletResponse>>(
        &self,
        _: &mut Context,
        _: &Admitted<op::CloseWallet>,
        _: CloseWalletRequest,
        _: &W,
    ) -> impl Future<Output = Result<CloseWalletResponse, Halt<WalletError>>> + Send {
        ready(Err(Halt::Passed(absent().into())))
    }

    async fn get_balance(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetBalance>,
        request: ProviderBalanceRequest,
    ) -> Result<ProviderBalanceResponse, Refusal<WalletError>> {
        let cause = Cause::operation("wallet.GetBalance");
        let wallet = request.wallet_id;
        let boundary = Boundary::new("wallet.GetBalance", "store", Moment::BeforeChange);
        self.wallets.boundaries.step_boundary(boundary);
        let read = ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move { self.wallets.balance(tx, wallet).await.map_err(stop) })
        });
        let balance = read.await.map_err(refusal)?;
        Ok(ProviderBalanceResponse {
            booked: balance.booked,
            held: balance.held,
            available: balance.available,
            blocked_sides: balance.blocked_sides,
            as_of: balance.as_of,
            stale: false,
        })
    }

    async fn list_entries(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListEntries>,
        request: ProviderEntriesRequest,
    ) -> Result<ProviderEntriesResponse, Refusal<WalletError>> {
        let cause = Cause::operation("wallet.ListEntries");
        let request = &request;
        let boundary = Boundary::new("wallet.ListEntries", "store", Moment::BeforeChange);
        self.wallets.boundaries.step_boundary(boundary);
        let read = ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move { self.wallets.entries(tx, request).await.map_err(stop) })
        });
        read.await.map_err(refusal)
    }

    async fn place_hold<W: CommitWith<DbStore, PlaceHoldResponse>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PlaceHold>,
        request: PlaceHoldRequest,
        with: &W,
    ) -> Result<PlaceHoldResponse, Halt<WalletError>> {
        let cause = Cause::operation("wallet.PlaceHold");
        self.change(ctx, admitted, cause, request, (&(), with))
            .await
    }

    async fn capture_hold<W: CommitWith<DbStore, ProviderPosting>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CaptureHold>,
        request: CaptureHoldRequest,
        with: &W,
    ) -> Result<ProviderPosting, Halt<WalletError>> {
        let cause = Cause::operation("wallet.CaptureHold");
        self.change(ctx, admitted, cause, request, (&(), with))
            .await
    }

    async fn release_hold<W: CommitWith<DbStore, ReleaseHoldResponse>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReleaseHold>,
        request: ReleaseHoldRequest,
        with: &W,
    ) -> Result<ReleaseHoldResponse, Halt<WalletError>> {
        let cause = Cause::operation("wallet.ReleaseHold");
        self.change(ctx, admitted, cause, request, (&(), with))
            .await
    }

    async fn post<W: CommitWith<DbStore, ProviderPosting>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Post>,
        request: PostRequest,
        with: &W,
    ) -> Result<ProviderPosting, Halt<WalletError>> {
        let cause = Cause::operation("wallet.Post");
        self.change(ctx, admitted, cause, request, (&(), with))
            .await
    }

    async fn reverse<W: CommitWith<DbStore, ProviderPosting>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Reverse>,
        request: ReverseRequest,
        with: &W,
    ) -> Result<ProviderPosting, Halt<WalletError>> {
        let cause = Cause::operation("wallet.Reverse");
        self.change(ctx, admitted, cause, request, (&(), with))
            .await
    }

    async fn get_posting(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPosting>,
        request: GetPostingRequest,
    ) -> Result<GetPostingResponse, Refusal<WalletError>> {
        let module = admitted.principal().calling_module();
        let module = module.ok_or(GeneralError::NotAllowed)?.name();
        let key = IdempotencyKey::parse(request.key.as_str())
            .map_err(|_| GeneralError::InvalidRequest { field: "key" })?;
        let key = &key;
        let cause = Cause::operation("wallet.GetPosting");
        let boundary = Boundary::new("wallet.GetPosting", "store", Moment::BeforeChange);
        self.wallets.boundaries.step_boundary(boundary);
        let read = ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move { self.wallets.outcome(tx, key, module).await.map_err(stop) })
        });
        let result = read.await.map_err(refusal)?;
        Ok(GetPostingResponse { result })
    }
}

/// The changes with a first part.
impl FirstThenBook for NativeProvider {
    async fn place_hold_after<F, W>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PlaceHold>,
        request: PlaceHoldRequest,
        first: &F,
        with: &W,
    ) -> Result<PlaceHoldResponse, Halt<WalletError>>
    where
        F: FirstPart<DbStore, PlaceHoldRequest>,
        W: CommitWith<DbStore, PlaceHoldResponse>,
    {
        let cause = Cause::operation("wallet.PlaceHold");
        self.change(ctx, admitted, cause, request, (first, with))
            .await
    }

    async fn capture_hold_after<F, W>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CaptureHold>,
        request: CaptureHoldRequest,
        first: &F,
        with: &W,
    ) -> Result<ProviderPosting, Halt<WalletError>>
    where
        F: FirstPart<DbStore, CaptureHoldRequest>,
        W: CommitWith<DbStore, ProviderPosting>,
    {
        let cause = Cause::operation("wallet.CaptureHold");
        self.change(ctx, admitted, cause, request, (first, with))
            .await
    }

    async fn release_hold_after<F, W>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReleaseHold>,
        request: ReleaseHoldRequest,
        first: &F,
        with: &W,
    ) -> Result<ReleaseHoldResponse, Halt<WalletError>>
    where
        F: FirstPart<DbStore, ReleaseHoldRequest>,
        W: CommitWith<DbStore, ReleaseHoldResponse>,
    {
        let cause = Cause::operation("wallet.ReleaseHold");
        self.change(ctx, admitted, cause, request, (first, with))
            .await
    }

    async fn post_after<F, W>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Post>,
        request: PostRequest,
        first: &F,
        with: &W,
    ) -> Result<ProviderPosting, Halt<WalletError>>
    where
        F: FirstPart<DbStore, PostRequest>,
        W: CommitWith<DbStore, ProviderPosting>,
    {
        let cause = Cause::operation("wallet.Post");
        self.change(ctx, admitted, cause, request, (first, with))
            .await
    }

    async fn reverse_after<F, W>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Reverse>,
        request: ReverseRequest,
        first: &F,
        with: &W,
    ) -> Result<ProviderPosting, Halt<WalletError>>
    where
        F: FirstPart<DbStore, ReverseRequest>,
        W: CommitWith<DbStore, ProviderPosting>,
    {
        let cause = Cause::operation("wallet.Reverse");
        self.change(ctx, admitted, cause, request, (first, with))
            .await
    }
}

pub(crate) fn refusal(stopped: Stop) -> Refusal<WalletError> {
    match stopped {
        Stop::Refused(refused) => Refusal::Passed(*refused),
        Stop::Database(error) => Refusal::Passed(Refused::from(passed(error))),
        // A read has no first part.
        Stop::First(_) => Refusal::Passed(Refused::from(GeneralError::NotAllowed)),
    }
}
