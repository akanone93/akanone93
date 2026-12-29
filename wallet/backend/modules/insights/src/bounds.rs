// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A figure is made from all of its rows or not at all: a query asks for one row more than is
//! allowed, and that row refuses the whole answer.

use crate::Fault;

/// The limit of a query that may answer `bound` rows.
pub(crate) fn one_more(bound: u32) -> i64 {
    i64::from(bound).saturating_add(1)
}

/// The rows, if there are no more than `bound`.
pub(crate) fn whole<T>(rows: Vec<T>, bound: u32) -> Result<Vec<T>, Fault> {
    if u32::try_from(rows.len()).is_ok_and(|n| n <= bound) {
        Ok(rows)
    } else {
        Err(Fault::TooMany)
    }
}
