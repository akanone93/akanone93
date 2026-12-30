// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one way to balances (wallets.md §4.1). The setting `wallet.mode` decides whether the own
//! ledger or the bank's wallet system answers; no answer tells which.
//!
//! The key of the table is that of the admitted call, and `commit_with` is the last part of the
//! function: the changes of the caller that become final together with the answer. A first part
//! before the booking is passed through [`FirstThenBook`].

use kit_contract::{Code, EntityRef, Hash, Token, UuidText};
use kit_ids::{BusinessDate, HoldId, Instant, JournalId, MovementId, PartyId, WalletId};
use kit_money::{Currency, Money};
use ledger::LedgerSide;

use crate::{WalletEntry, WalletError, WalletHoldReason, WalletKind, WalletSides};

mod confirmed;
mod declared;
mod first;
#[cfg(feature = "suite")]
pub mod suite;

kit_contract::choice! {
    /// Where one line of a posting stands.
    pub enum ProviderPlace {
        /// A wallet of a customer.
        Wallet(WalletId) = "wallet_id";
        /// Another account of the institution.
        Account(ProviderAccount) = "account";
    }

    /// For what an amount is held.
    pub enum ProviderHoldFor {
        /// A movement.
        Movement(MovementId) = "movement_id";
        /// A restriction of the wallet.
        Restriction(UuidText) = "restriction_id";
    }

    /// Which part of a hold is given back.
    pub enum ProviderRelease {
        /// This amount.
        Amount(Money) = "amount";
        /// All that is left; always true.
        All(bool) = "all";
    }

    /// What became of the request with a key.
    pub enum ProviderResult {
        /// The wallet was opened.
        Opened(OpenWalletResponse) = "opened";
        /// The wallet was closed.
        Closed(CloseWalletResponse) = "closed";
        /// The amount was held.
        Held(PlaceHoldResponse) = "held";
        /// The hold was used, or lines were posted or taken back.
        Posted(ProviderPosting) = "posted";
        /// The hold was given back.
        Released(ReleaseHoldResponse) = "released";
        /// It was refused with this code; nothing was changed.
        Refused(Code) = "refused";
        /// Nothing was carried out, for certain; always true.
        NotKnown(bool) = "not_known";
    }
}

kit_contract::message! {
    /// An account that is no wallet of a customer.
    pub struct ProviderAccount {
        /// The code in the chart of accounts.
        account_code: Code,
        /// Whose it is; absent for an account of the institution itself.
        owner_ref: Option<EntityRef>,
    }

    /// One line of a posting.
    pub struct ProviderLine {
        /// Where it stands.
        place: ProviderPlace,
        /// The side.
        side: LedgerSide,
        /// The amount, above zero.
        amount: Money,
    }

    /// A person who has confirmed.
    pub struct ProviderApprover {
        /// The person.
        party_id: PartyId,
        /// Hash of the evidence that `identity` has checked.
        evidence_hash: Hash,
    }

    /// The balance of one wallet after a change.
    pub struct ProviderBalance {
        /// The wallet.
        wallet_id: WalletId,
        /// What is booked.
        booked: Money,
        /// What can be used.
        available: Money,
    }

    /// A posting that is final.
    pub struct ProviderPosting {
        /// The posting.
        posting_id: JournalId,
        /// When it was booked.
        booked_at: Instant,
        /// The wallets that it has changed.
        balances: Vec<ProviderBalance>,
    }

    /// Request of `OpenWallet`.
    pub struct OpenWalletRequest {
        /// The wallet, whose ID the module has chosen.
        wallet_id: WalletId,
        /// The kind.
        kind: WalletKind,
        /// The currency.
        currency: Currency,
        /// Kind of the owner.
        owner_kind: Code,
        /// Level of the owner.
        level: Option<Code>,
    }

    /// Answer of `OpenWallet`.
    pub struct OpenWalletResponse {
        /// Sides on which it is blocked.
        blocked_sides: WalletSides,
    }

    /// Request of `CloseWallet`.
    pub struct CloseWalletRequest {
        /// The wallet.
        wallet_id: WalletId,
    }

    /// Answer of `CloseWallet`.
    pub struct CloseWalletResponse {}

    /// Request of `GetBalance`.
    pub struct ProviderBalanceRequest {
        /// The wallet.
        wallet_id: WalletId,
    }

    /// Answer of `GetBalance`: one consistent state.
    pub struct ProviderBalanceResponse {
        /// What is booked.
        booked: Money,
        /// Sum of the active holds.
        held: Money,
        /// What can be used.
        available: Money,
        /// Sides on which it is blocked.
        blocked_sides: WalletSides,
        /// Time of the state.
        as_of: Instant,
        /// Whether these are the last known values. Nothing may be decided on them.
        stale: bool,
    }

    /// Request of `ListEntries`.
    pub struct ProviderEntriesRequest {
        /// The wallet.
        wallet_id: WalletId,
        /// Not before this day.
        from_date: Option<BusinessDate>,
        /// Not after this day.
        to_date: Option<BusinessDate>,
        /// 1 to 100 entries; 20 if absent.
        page_size: Option<u32>,
        /// Token of the answer before.
        page_token: Option<Token>,
    }

    /// Answer of `ListEntries`: every entry once, newest first, always in the same order.
    pub struct ProviderEntriesResponse {
        /// The entries of this page.
        entries: Vec<WalletEntry>,
        /// Token of the next page; absent at the end.
        next_page_token: Option<Token>,
    }

    /// Request of `PlaceHold`.
    pub struct PlaceHoldRequest {
        /// The wallet.
        wallet_id: WalletId,
        /// The amount.
        amount: Money,
        /// Why it is held.
        reason_code: WalletHoldReason,
        /// When the hold ends.
        expires_at: Instant,
        /// For what it is held.
        held_for: ProviderHoldFor,
        /// The persons who have confirmed; empty for rules, schedules and staff.
        approved_by: Vec<ProviderApprover>,
        /// The hold that is prolonged; absent for a new one.
        hold_id: Option<HoldId>,
    }

    /// Answer of `PlaceHold`.
    pub struct PlaceHoldResponse {
        /// The hold.
        hold_id: HoldId,
        /// What can still be used.
        available: Money,
    }

    /// Request of `CaptureHold`.
    pub struct CaptureHoldRequest {
        /// The hold.
        hold_id: HoldId,
        /// The movement.
        movement_id: MovementId,
        /// Type of the movement.
        r#type: Code,
        /// The lines, which balance in each currency.
        lines: Vec<ProviderLine>,
        /// Whether what is left of the hold is given back.
        release_rest: bool,
    }

    /// Request of `ReleaseHold`.
    pub struct ReleaseHoldRequest {
        /// The hold.
        hold_id: HoldId,
        /// How much of it.
        part: ProviderRelease,
    }

    /// Answer of `ReleaseHold`.
    pub struct ReleaseHoldResponse {
        /// What can be used now.
        available: Money,
    }

    /// Request of `Post`.
    pub struct PostRequest {
        /// The movement.
        movement_id: MovementId,
        /// Type of the movement.
        r#type: Code,
        /// The lines, which balance in each currency.
        lines: Vec<ProviderLine>,
        /// Date from which the amounts count.
        value_date: BusinessDate,
        /// The persons who have confirmed; empty for rules, schedules and staff.
        approved_by: Vec<ProviderApprover>,
    }

    /// Request of `Reverse`.
    pub struct ReverseRequest {
        /// The posting that is taken back.
        posting_id: JournalId,
        /// The lines that are taken back; empty for all.
        lines: Vec<ProviderLine>,
        /// Why.
        reason_code: Code,
    }

    /// Request of `GetPosting`.
    pub struct GetPostingRequest {
        /// The key of the change that is asked for.
        key: UuidText,
    }

    /// Answer of `GetPosting`.
    pub struct GetPostingResponse {
        /// What became of it.
        result: ProviderResult,
    }
}

kit_contract::interface! {
    /// Reads and changes balances, in both modes alike (`WAL-020`).
    pub trait WalletProvider, ProviderDoor, WalletError {
        /// Opens the account of a wallet. Never two for one key or one wallet.
        acts OpenWallet(declared::OPEN_WALLET) fn open_wallet(OpenWalletRequest) -> OpenWalletResponse;
        /// Closes a wallet with a balance of zero and no active hold.
        commits CloseWallet(declared::CLOSE_WALLET) fn close_wallet(CloseWalletRequest) -> CloseWalletResponse;
        /// The balance of a wallet.
        reads GetBalance(declared::GET_BALANCE) fn get_balance(ProviderBalanceRequest) -> ProviderBalanceResponse;
        /// The entries of a wallet, in pages.
        reads ListEntries(declared::LIST_ENTRIES) fn list_entries(ProviderEntriesRequest) -> ProviderEntriesResponse;
        /// Holds an amount, or prolongs a hold without releasing it in between.
        commits PlaceHold(declared::PLACE_HOLD) fn place_hold(PlaceHoldRequest) -> PlaceHoldResponse;
        /// Uses a hold. Hold and posting change together or not at all.
        commits CaptureHold(declared::CAPTURE_HOLD) fn capture_hold(CaptureHoldRequest) -> ProviderPosting;
        /// Gives back a hold or a part of it.
        commits ReleaseHold(declared::RELEASE_HOLD) fn release_hold(ReleaseHoldRequest) -> ReleaseHoldResponse;
        /// Books all lines or none.
        commits Post(declared::POST) fn post(PostRequest) -> ProviderPosting;
        /// Takes back a posting or a part of it; all parts never add up to more than it.
        commits Reverse(declared::REVERSE) fn reverse(ReverseRequest) -> ProviderPosting;
        /// What became of the change with a key. `NotKnown` only when it is certain that nothing
        /// was carried out; while nobody knows, the refusal is `WLT-0010`.
        reads GetPosting(declared::GET_POSTING) fn get_posting(GetPostingRequest) -> GetPostingResponse;
    }
}

pub(crate) use confirmed::confirmed;
pub use first::{FirstPart, FirstStop, FirstThenBook};

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../provider.json");
