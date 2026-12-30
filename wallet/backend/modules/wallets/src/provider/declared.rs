// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The declarations of the operations of `WalletProvider`.

use kit_contract::{Access, Approval, Assurance, Effect, Module, Operation};

/// The modules that may change balances: `wallets` itself and those that the module map lets
/// call it.
const CHANGERS: &[Module] = &[
    Module::Wallets,
    Module::Movement,
    Module::Settlement,
    Module::Risk,
    Module::Onboarding,
    Module::Accounts,
    Module::Transfers,
    Module::Payments,
    Module::Cards,
    Module::Lending,
    Module::Savings,
    Module::Agents,
    Module::Merchants,
    Module::Business,
    Module::Marketplace,
    Module::Migration,
];

/// The modules that may read balances: the same, and the one that reads every module.
const READERS: &[Module] = &[
    Module::Wallets,
    Module::Movement,
    Module::Settlement,
    Module::Risk,
    Module::Onboarding,
    Module::Accounts,
    Module::Transfers,
    Module::Payments,
    Module::Cards,
    Module::Lending,
    Module::Savings,
    Module::Agents,
    Module::Merchants,
    Module::Business,
    Module::Marketplace,
    Module::Reporting,
    Module::Migration,
];

/// Declares one constant for each operation: its effect, its name and its steps.
macro_rules! operations {
    ($($constant:ident = $effect:ident($callers:ident) $name:literal $steps:expr;)+) => {$(
        pub(super) const $constant: Operation = Operation {
            name: $name,
            full_name: concat!("wallet.WalletProvider.", $name),
            effect: Effect::$effect,
            access: &[Access::modules($callers, &[Approval::None])],
            permissions: &[],
            feature: "",
            assurance: Assurance::Al0,
            steps: $steps,
            acts: &[],
            confirmation: "",
            part: "",
            takes_id: true,
        };
    )+};
}

operations! {
    OPEN_WALLET = Acts(CHANGERS) "OpenWallet" &["open_wallet"];
    CLOSE_WALLET = Acts(CHANGERS) "CloseWallet" &["close_wallet"];
    GET_BALANCE = Reads(READERS) "GetBalance" &[];
    LIST_ENTRIES = Reads(READERS) "ListEntries" &[];
    PLACE_HOLD = Acts(CHANGERS) "PlaceHold" &["place_hold"];
    CAPTURE_HOLD = Acts(CHANGERS) "CaptureHold" &["capture_hold"];
    RELEASE_HOLD = Acts(CHANGERS) "ReleaseHold" &["release_hold"];
    POST = Acts(CHANGERS) "Post" &["post"];
    REVERSE = Acts(CHANGERS) "Reverse" &["reverse"];
    GET_POSTING = Reads(READERS) "GetPosting" &[];
}
