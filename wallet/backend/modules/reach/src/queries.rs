// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every query of the module.

use kit_db::RowId;

kit_db::queries! {
    module = "reach", list = ALL;
    /// Whether a customer has chosen USSD or has refused it.
    read UssdChoice = "queries/ussd_choice.sql": (RowId) -> (Option<String>);
}
