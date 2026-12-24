// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! [`WalletProvider`] in `native` mode. Every change is carried out at most once, in one
//! transaction with its answer: a repeat of a key is answered from the stored answer and
//! reaches neither the checks nor the ledger. A change that is not answered from there passes
//! every check of the present state. A refusal is not stored, so its repeat is checked again.

mod changes;
mod once;

use core::future::{Future, ready};

use kit_contract::{Admitted, CommitWith, DbStore, Halt, Refusal, Refused};
use kit_db::{Cause, Context, Database};
use kit_errors::GeneralError;

use crate::provider::{
    CaptureHoldRequest, CloseWalletRequest, CloseWalletResponse, GetPostingRequest,
    GetPostingResponse, OpenWalletRequest, OpenWalletResponse, PlaceHoldRequest, PlaceHoldResponse,
    PostRequest, ProviderBalanceRequest, ProviderBalanceResponse, ProviderEntriesRequest,
    ProviderEntriesResponse, ProviderPosting, ReleaseHoldRequest, ReleaseHoldResponse,
    ReverseRequest, WalletProvider, op,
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
        let read = ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move { self.wallets.balance(tx, wallet).await.map_err(stop) })
        });
        let balance = read.await.map_err(|stopped: Stop| match stopped {
            Stop::Refused(refused) => Refusal::Passed(*refused),
            Stop::Database(error) => Refusal::Passed(Refused::from(passed(error))),
        })?;
        Ok(ProviderBalanceResponse {
            booked: balance.booked,
            held: balance.held,
            available: balance.available,
            blocked_sides: balance.blocked_sides,
            as_of: balance.as_of,
            stale: false,
        })
    }

    fn list_entries(
        &self,
        _: &mut Context,
        _: &Admitted<op::ListEntries>,
        _: ProviderEntriesRequest,
    ) -> impl Future<Output = Result<ProviderEntriesResponse, Refusal<WalletError>>> + Send {
        ready(Err(absent().into()))
    }

    async fn place_hold<W: CommitWith<DbStore, PlaceHoldResponse>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PlaceHold>,
        request: PlaceHoldRequest,
        with: &W,
    ) -> Result<PlaceHoldResponse, Halt<WalletError>> {
        let cause = Cause::operation("wallet.PlaceHold");
        self.change(ctx, admitted, cause, request, with).await
    }

    async fn capture_hold<W: CommitWith<DbStore, ProviderPosting>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CaptureHold>,
        request: CaptureHoldRequest,
        with: &W,
    ) -> Result<ProviderPosting, Halt<WalletError>> {
        let cause = Cause::operation("wallet.CaptureHold");
        self.change(ctx, admitted, cause, request, with).await
    }

    async fn release_hold<W: CommitWith<DbStore, ReleaseHoldResponse>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReleaseHold>,
        request: ReleaseHoldRequest,
        with: &W,
    ) -> Result<ReleaseHoldResponse, Halt<WalletError>> {
        let cause = Cause::operation("wallet.ReleaseHold");
        self.change(ctx, admitted, cause, request, with).await
    }

    async fn post<W: CommitWith<DbStore, ProviderPosting>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Post>,
        request: PostRequest,
        with: &W,
    ) -> Result<ProviderPosting, Halt<WalletError>> {
        let cause = Cause::operation("wallet.Post");
        self.change(ctx, admitted, cause, request, with).await
    }

    fn reverse<W: CommitWith<DbStore, ProviderPosting>>(
        &self,
        _: &mut Context,
        _: &Admitted<op::Reverse>,
        _: ReverseRequest,
        _: &W,
    ) -> impl Future<Output = Result<ProviderPosting, Halt<WalletError>>> + Send {
        ready(Err(Halt::Passed(absent().into())))
    }

    fn get_posting(
        &self,
        _: &mut Context,
        _: &Admitted<op::GetPosting>,
        _: GetPostingRequest,
    ) -> impl Future<Output = Result<GetPostingResponse, Refusal<WalletError>>> + Send {
        ready(Err(absent().into()))
    }
}
