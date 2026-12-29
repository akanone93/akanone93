// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every module of this program has around it.

use std::sync::Arc;

use kit_program::alerts::Alerts;

use crate::chosen::House;
use crate::net::Net;

/// The other parts, the institution and the alerts of one module.
pub(crate) struct Around {
    pub(crate) net: Arc<Net>,
    pub(crate) house: House,
    pub(crate) alerts: Alerts,
}
