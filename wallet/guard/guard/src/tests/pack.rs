// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A proof put together by hand, for entries that no ceremony has made.

use proofs::Instant;

use crate::store::journal::Field as _;

#[derive(Default)]
pub(crate) struct Pack(pub(crate) Vec<u8>);

impl Pack {
    pub(crate) fn bytes(mut self, value: &[u8]) -> Self {
        crate::store::journal::put_bytes(&mut self.0, value);
        self
    }

    pub(crate) fn text(self, value: &str) -> Self {
        self.bytes(value.as_bytes())
    }

    pub(crate) fn number(mut self, value: u64) -> Self {
        value.put(&mut self.0);
        self
    }

    pub(crate) fn at(self, at: Instant) -> Self {
        self.number(at.as_millis())
    }
}
