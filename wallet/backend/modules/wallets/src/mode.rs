// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The setting `wallet.mode` (wallets.md §4.1, §9). A wallet belongs to the mode in which its
//! account was made; only a migration run moves it (`MIG-080`), so another or an unknown mode
//! is refused, and with it every change while a hold stands.

use kit_errors::GeneralError;

/// Who holds the balances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalletMode {
    /// The own ledger.
    Native,
    /// The bank's wallet system.
    Connected,
}

impl WalletMode {
    /// The value of the setting; an unknown one is none.
    ///
    /// # Errors
    /// `InvalidRequest`.
    pub fn parse(text: &str) -> Result<Self, GeneralError> {
        match text {
            "native" => Ok(Self::Native),
            "connected" => Ok(Self::Connected),
            _ => Err(GeneralError::InvalidRequest {
                field: "wallet.mode",
            }),
        }
    }
}

/// The provider of balances of the configured mode (`WAL-020`).
#[derive(Clone)]
pub struct ModalProvider {
    pub(crate) mode: WalletMode,
    pub(crate) native: crate::NativeProvider,
    pub(crate) connected: crate::Connected,
    pub(crate) database: kit_db::Database,
}

impl ModalProvider {
    /// Both providers and the value of `wallet.mode`.
    #[must_use]
    pub const fn new(
        mode: WalletMode,
        native: crate::NativeProvider,
        connected: crate::Connected,
        database: kit_db::Database,
    ) -> Self {
        Self {
            mode,
            native,
            connected,
            database,
        }
    }
}
