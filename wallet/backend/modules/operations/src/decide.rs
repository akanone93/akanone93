// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Decisions on items.

use kit_db::Tx;
use kit_ids::StaffId;

use crate::module::OpsModule;

impl<P> OpsModule<P> {
    /// No decision is kept yet.
    #[expect(clippy::unused_self, reason = "no operation decides yet")]
    pub(crate) fn no_decision(&self, _: &mut Tx<'_>, _: StaffId, _: &str) {}
}
