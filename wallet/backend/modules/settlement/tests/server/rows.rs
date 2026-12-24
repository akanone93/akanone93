// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The requirements of agreements, payout accounts, payouts and their ends, one case each.

/// The confirmation of the owner as the samples have it.
pub(crate) fn confirmation() -> kit_contract::Confirmation {
    let request: Option<settlement::SetPayoutAccountRequest> =
        kit_contract::suite::request::<settlement::op::SetPayoutAccount>(
            settlement::CASES,
            "a payout account is registered",
        );
    request.unwrap().confirmation
}
