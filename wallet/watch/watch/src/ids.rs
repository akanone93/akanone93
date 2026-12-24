// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The IDs that stop orders and covers name.

use wallet_verify::Fault;

const LETTERS: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// `prefix` and the 26 letters of a 128-bit number.
pub(crate) fn id(prefix: &str, number: u128) -> Result<String, Fault> {
    let mut all = String::from(prefix);
    for place in (0..26_u32).rev() {
        let shift = place.checked_mul(5).ok_or(Fault::Form)?;
        let index = usize::try_from((number >> shift) & 31).map_err(|_| Fault::Form)?;
        all.push(char::from(*LETTERS.get(index).ok_or(Fault::Form)?));
    }
    Ok(all)
}

/// The ledger account ID of the key that the ledger stores.
pub(crate) fn account(uuid: &str) -> Result<String, Fault> {
    let hex: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&hex, 16).map_err(|_| Fault::Form)?;
    id("lac_", number)
}
