// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! [`WalletProvider`] by the configured mode (wallets.md §4.1); a wallet of the other mode is
//! refused.

use kit_contract::{Admitted, CommitWith, DbStore, Halt, Refusal};
use kit_db::{Context, RowId};
use kit_ids::{HoldId, WalletId};
use kit_money::Money;

use super::remote::{ABSENT, Halted, down, general, halt};
use super::transfer::row;
use crate::provider::{
    CaptureHoldRequest, CloseWalletRequest, CloseWalletResponse, GetPostingRequest,
    GetPostingResponse, OpenWalletRequest, OpenWalletResponse, PlaceHoldRequest, PlaceHoldResponse,
    PostRequest, ProviderBalanceRequest, ProviderBalanceResponse, ProviderEntriesRequest,
    ProviderEntriesResponse, ProviderPlace, ProviderPosting, ReleaseHoldRequest,
    ReleaseHoldResponse, ReverseRequest, WalletProvider, op,
};
use crate::queries::{HoldRead, RemoteWallet};
use crate::{ModalProvider, WalletError, WalletMode, WalletSides};

impl ModalProvider {
    /// Refuses a wallet whose account was made in the other mode.
    async fn in_mode(&self, ctx: &mut Context, wallet: WalletId) -> Result<(), Halted> {
        let tied = self
            .connected
            .commit(ctx, "mode", move |tx| {
                Box::pin(
                    async move { Ok(tx.optional::<RemoteWallet>((row(wallet),)).await?.is_some()) },
                )
            })
            .await
            .map_err(halt)?;
        if tied == (self.mode == WalletMode::Connected) {
            Ok(())
        } else {
            Err(general(ABSENT))
        }
    }

    /// Whether the hold was placed at the provider; it must fit the mode.
    async fn hold_in_mode(&self, ctx: &mut Context, hold: HoldId) -> Result<(), Halted> {
        let run = RowId::new(hold.to_bytes());
        let remote = self
            .connected
            .commit(ctx, "hold mode", move |tx| {
                Box::pin(async move { Ok(tx.optional::<HoldRead>((run,)).await?.is_some()) })
            })
            .await
            .map_err(halt)?;
        if remote == (self.mode == WalletMode::Connected) {
            Ok(())
        } else {
            Err(general(ABSENT))
        }
    }
}

impl WalletProvider for ModalProvider {
    type Store = DbStore;

    async fn open_wallet(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::OpenWallet>,
        request: OpenWalletRequest,
    ) -> Result<OpenWalletResponse, Halted> {
        match self.mode {
            WalletMode::Native => self.native.open_wallet(ctx, admitted, request).await,
            WalletMode::Connected => Err(general(ABSENT)),
        }
    }

    async fn close_wallet<W: CommitWith<DbStore, CloseWalletResponse>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CloseWallet>,
        request: CloseWalletRequest,
        with: &W,
    ) -> Result<CloseWalletResponse, Halted> {
        self.in_mode(ctx, request.wallet_id).await?;
        match self.mode {
            WalletMode::Native => self.native.close_wallet(ctx, admitted, request, with).await,
            WalletMode::Connected => Err(general(ABSENT)),
        }
    }

    async fn get_balance(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetBalance>,
        request: ProviderBalanceRequest,
    ) -> Result<ProviderBalanceResponse, Refusal<WalletError>> {
        let refused = |halted: Halted| match halted {
            Halt::Passed(refused) => Refusal::Passed(refused),
            Halt::Module(error) => Refusal::Module(error),
            Halt::Unknown(_) => Refusal::Passed(down().into()),
        };
        self.in_mode(ctx, request.wallet_id)
            .await
            .map_err(refused)?;
        if self.mode == WalletMode::Native {
            return self.native.get_balance(ctx, admitted, request).await;
        }
        let view = self.connected.balance(ctx, request.wallet_id).await;
        let view = view.map_err(|fault| refused(halt(fault)))?;
        let held = view
            .booked
            .minor_units()
            .saturating_sub(view.available.minor_units());
        let wallet = request.wallet_id;
        let sides = self
            .connected
            .commit(ctx, "sides", move |tx| {
                let wallets = self.connected.wallets.clone();
                Box::pin(async move { wallets.blocked_sides(tx, row(wallet)).await })
            })
            .await
            .map_err(|fault| refused(halt(fault)))?;
        Ok(ProviderBalanceResponse {
            booked: view.booked,
            held: Money::new(view.booked.currency(), held),
            available: view.available,
            blocked_sides: sides.unwrap_or(WalletSides::Both),
            as_of: view.as_of,
            stale: view.stale,
        })
    }

    async fn list_entries(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListEntries>,
        request: ProviderEntriesRequest,
    ) -> Result<ProviderEntriesResponse, Refusal<WalletError>> {
        match self.mode {
            WalletMode::Native => self.native.list_entries(ctx, admitted, request).await,
            // The connector is not asked for entries yet; the mirror has none per wallet.
            WalletMode::Connected => Err(Refusal::Passed(ABSENT.into())),
        }
    }

    async fn place_hold<W: CommitWith<DbStore, PlaceHoldResponse>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PlaceHold>,
        request: PlaceHoldRequest,
        with: &W,
    ) -> Result<PlaceHoldResponse, Halted> {
        self.in_mode(ctx, request.wallet_id).await?;
        match self.mode {
            WalletMode::Native => self.native.place_hold(ctx, admitted, request, with).await,
            WalletMode::Connected => self.connected_hold(ctx, admitted, request, with).await,
        }
    }

    async fn capture_hold<W: CommitWith<DbStore, ProviderPosting>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CaptureHold>,
        request: CaptureHoldRequest,
        with: &W,
    ) -> Result<ProviderPosting, Halted> {
        self.hold_in_mode(ctx, request.hold_id).await?;
        match self.mode {
            WalletMode::Native => self.native.capture_hold(ctx, admitted, request, with).await,
            WalletMode::Connected => self.connected_capture(ctx, admitted, request, with).await,
        }
    }

    async fn release_hold<W: CommitWith<DbStore, ReleaseHoldResponse>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReleaseHold>,
        request: ReleaseHoldRequest,
        with: &W,
    ) -> Result<ReleaseHoldResponse, Halted> {
        self.hold_in_mode(ctx, request.hold_id).await?;
        match self.mode {
            WalletMode::Native => self.native.release_hold(ctx, admitted, request, with).await,
            WalletMode::Connected => self.connected_release(ctx, admitted, request, with).await,
        }
    }

    async fn post<W: CommitWith<DbStore, ProviderPosting>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Post>,
        request: PostRequest,
        with: &W,
    ) -> Result<ProviderPosting, Halted> {
        for line in &request.lines {
            if let ProviderPlace::Wallet(wallet) = line.place {
                self.in_mode(ctx, wallet).await?;
            }
        }
        match self.mode {
            WalletMode::Native => self.native.post(ctx, admitted, request, with).await,
            WalletMode::Connected => self.connected_post(ctx, admitted, request, with).await,
        }
    }

    async fn reverse<W: CommitWith<DbStore, ProviderPosting>>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Reverse>,
        request: ReverseRequest,
        with: &W,
    ) -> Result<ProviderPosting, Halted> {
        match self.mode {
            WalletMode::Native => self.native.reverse(ctx, admitted, request, with).await,
            // A reversal by posting ID goes through `Connected::reverse`.
            WalletMode::Connected => Err(general(ABSENT)),
        }
    }

    async fn get_posting(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPosting>,
        request: GetPostingRequest,
    ) -> Result<GetPostingResponse, Refusal<WalletError>> {
        match self.mode {
            WalletMode::Native => self.native.get_posting(ctx, admitted, request).await,
            WalletMode::Connected => self.connected_outcome(ctx, admitted, request).await,
        }
    }
}
