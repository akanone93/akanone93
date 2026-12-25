// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use api::sealed::AnswerKey;
use api::{Api, Arrival, Config, Forward, KeyDocument, Refused};
use gateway_sim::suite::request;
use gateway_sim::{Bank, Gateway, Make, MemoryShared, NOW, SimulatedPlatform, at};
use kit_contract::Operation;

/// Reads, needs `AL2`.
pub(crate) const READS: &str = "wallet.GetBalance";
/// Changes, needs `AL2`.
pub(crate) const CHANGES: &str = "movement.Quote";

/// Every declared operation of every module.
pub(crate) fn all() -> Vec<&'static Operation> {
    [
        cards::OPERATIONS,
        configuration::OPERATIONS,
        connectors::OPERATIONS,
        consent::OPERATIONS,
        guard::OPERATIONS,
        identity::OPERATIONS,
        ledger::OPERATIONS,
        messages::OPERATIONS,
        migration::OPERATIONS,
        movement::OPERATIONS,
        operations::OPERATIONS,
        parties::OPERATIONS,
        pin::OPERATIONS,
        reach::OPERATIONS,
        reporting::OPERATIONS,
        risk::OPERATIONS,
        staff::OPERATIONS,
        wallets::OPERATIONS,
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub(crate) struct Stage {
    pub(crate) bank: Bank,
    pub(crate) platform: SimulatedPlatform,
    pub(crate) api: Api<SimulatedPlatform, MemoryShared>,
    pub(crate) document: KeyDocument,
}

impl Stage {
    pub(crate) fn new() -> Self {
        Self::with(|_| {})
    }

    pub(crate) fn with(change: impl FnOnce(&mut Config)) -> Self {
        let bank = Bank::new();
        let platform = SimulatedPlatform::new();
        let mut config = bank.config(&platform);
        change(&mut config);
        let api = bank.api(&platform, &all(), config);
        let document = bank.document(&api, &[], NOW);
        Self {
            bank,
            platform,
            api,
            document,
        }
    }

    /// Through the gateway, for a device of this level.
    pub(crate) async fn through(
        &self,
        body: &[u8],
        level: &str,
        now: i64,
    ) -> Result<Forward, Refused> {
        let assertion = self
            .platform
            .assertion(level, request(body), at(now))
            .unwrap();
        self.present(&assertion, body, now).await
    }

    /// With this assertion.
    pub(crate) async fn present(
        &self,
        assertion: &str,
        body: &[u8],
        now: i64,
    ) -> Result<Forward, Refused> {
        let arrival = Arrival::Gateway {
            assertion,
            request: request(body),
        };
        self.api.decide(arrival, at(now)).await
    }

    pub(crate) async fn second(&self, body: &[u8], now: i64) -> Result<Forward, Refused> {
        self.api.decide(Arrival::Second { body }, at(now)).await
    }

    pub(crate) fn call(&self, make: &Make) -> (Vec<u8>, AnswerKey) {
        self.bank.call(&self.document, make)
    }

    /// Makes, seals and sends a call of an `AL2` device.
    pub(crate) async fn send(&self, make: &Make) -> Result<Forward, Refused> {
        self.through(&self.call(make).0, "AL2", make.made).await
    }
}
