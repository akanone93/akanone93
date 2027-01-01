// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What other modules have tied to a wallet, asked over the network before it is closed
//! (`WAL-080`). All of them are asked at the same time. One that is silent leaves the wallet
//! open: nobody knows then whether it is free.

use core::net::SocketAddr;
use core::time::Duration;
use std::sync::Arc;

use kit_contract::Module;
use kit_contract::shared::wallet_use::Use;
use kit_db::Work;
use kit_errors::GeneralError;
use kit_ids::{SystemClock, WalletId};
use kit_program::ask::Asking;
use kit_program::config::{ConfigFault, Settings};
use kit_program::part::Common;
use kit_program::run::StartFault;
use kit_program::shared::together;
use wallets::{Uses, WalletObstacle};

/// When somebody who wanted to close a wallet tries again.
const AGAIN: Duration = Duration::from_secs(5);

/// The modules that tie something to wallets, with their addresses in the file.
const TIED: [(Module, &str, &str); 8] = [
    (Module::Cards, "cards.address", "wallet.v1.CardService"),
    (
        Module::Lending,
        "lending.address",
        "wallet.v1.LendingService",
    ),
    (
        Module::Savings,
        "savings.address",
        "wallet.v1.SavingsService",
    ),
    (
        Module::Transfers,
        "transfers.address",
        "wallet.v1.TransferService",
    ),
    (
        Module::Payments,
        "payments.address",
        "wallet.v1.PaymentService",
    ),
    (Module::Agents, "agents.address", "wallet.v1.AgentService"),
    (
        Module::Merchants,
        "merchants.address",
        "wallet.v1.MerchantService",
    ),
    (
        Module::Business,
        "business.address",
        "wallet.v1.BusinessService",
    ),
];

/// The settings of this file, for the list of known settings. Without all of them no wallet
/// that somebody could still need is ever closed.
pub const TIE_KEYS: [&str; 8] = [
    "cards.address",
    "lending.address",
    "savings.address",
    "transfers.address",
    "payments.address",
    "agents.address",
    "merchants.address",
    "business.address",
];

/// The addresses that the file names.
#[derive(Default)]
pub(crate) struct Tied(Vec<(Module, SocketAddr, &'static str)>);

impl Tied {
    pub(crate) fn read(settings: &Settings) -> Result<Self, ConfigFault> {
        let named = TIED.iter().filter(|(_, key, _)| settings.text(key).is_ok());
        let read = named.map(|(of, key, service)| Ok((*of, settings.address(key)?, *service)));
        read.collect::<Result<_, _>>().map(Self)
    }

    pub(crate) fn ports(&self) -> impl Iterator<Item = u16> {
        self.0.iter().map(|(_, address, _)| address.port())
    }

    /// The connections of the module `wallets`.
    pub(crate) fn open(self, common: &Common) -> Result<Arc<Ties>, StartFault> {
        let asking = Asking::new(
            Module::Wallets,
            common.home,
            common.source()?,
            Arc::new(SystemClock),
        );
        let all = self.0.into_iter();
        let asking = all.fold(asking, |asking, (of, address, service)| {
            asking.reaching(of, address, service)
        });
        Ok(Arc::new(Ties(asking)))
    }
}

/// The modules that are asked.
pub(crate) struct Ties(Asking);

fn obstacle(found: Use) -> WalletObstacle {
    WalletObstacle {
        kind: found.kind,
        reference: Some(found.reference),
        next_step: found.next_step,
    }
}

impl Uses for Ties {
    fn of(
        &self,
        wallet: WalletId,
        closing: Option<Module>,
    ) -> Work<'_, Vec<WalletObstacle>, GeneralError> {
        Box::pin(async move {
            let asked = TIED.iter().filter(|(of, ..)| Some(*of) != closing);
            let answers = together(asked.map(|(of, ..)| self.0.uses(*of, wallet))).await;
            let mut all = Vec::new();
            for answer in answers {
                let found =
                    answer.map_err(|_| GeneralError::DependencyUnavailable { after: AGAIN })?;
                all.extend(found.into_iter().map(obstacle));
            }
            Ok(all)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: WAL-080.
    #[test]
    fn exactly_the_modules_of_the_shared_interface_are_asked() {
        for module in Module::ALL {
            let named = TIED.iter().any(|(of, ..)| of == module);
            let may = kit_request::shares(Module::Wallets, *module, "WalletUse.ListUses");
            assert_eq!(named, may, "{module:?}");
        }
        for ((of, key, service), known) in TIED.iter().zip(TIE_KEYS) {
            assert_eq!(*key, known);
            let declared = kit_declared::SERVICES.iter().find(|one| one.module == *of);
            assert_eq!(declared.map(|one| one.name), Some(*service));
        }
    }
}
