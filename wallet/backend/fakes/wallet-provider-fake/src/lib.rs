// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The fake of `wallets::provider`: it holds and posts as its script says, keeps the first
//! answer of every key, and makes the changes of its caller with it. For tests and the local
//! cell only.

kit_contract::fake! {
    /// Answers for `wallets::provider::WalletProvider` as its script says.
    pub struct WalletProviderFake for wallets::provider: WalletProvider(wallets::WalletError);
        acts OpenWallet fn open_wallet(OpenWalletRequest) -> OpenWalletResponse;
        commits CloseWallet fn close_wallet(CloseWalletRequest) -> CloseWalletResponse;
        reads GetBalance fn get_balance(ProviderBalanceRequest) -> ProviderBalanceResponse;
        reads ListEntries fn list_entries(ProviderEntriesRequest) -> ProviderEntriesResponse;
        commits PlaceHold fn place_hold(PlaceHoldRequest) -> PlaceHoldResponse;
        commits CaptureHold fn capture_hold(CaptureHoldRequest) -> ProviderPosting;
        commits ReleaseHold fn release_hold(ReleaseHoldRequest) -> ReleaseHoldResponse;
        commits Post fn post(PostRequest) -> ProviderPosting;
        commits Reverse fn reverse(ReverseRequest) -> ProviderPosting;
        reads GetPosting fn get_posting(GetPostingRequest) -> GetPostingResponse;
}
