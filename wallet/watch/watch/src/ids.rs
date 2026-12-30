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
    prefixed("lac_", uuid)
}

/// The ID with this prefix of the key that the cell stores.
pub(crate) fn prefixed(prefix: &str, uuid: &str) -> Result<String, Fault> {
    let hex: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&hex, 16).map_err(|_| Fault::Form)?;
    id(prefix, number)
}

/// The key that the cell stores for an ID.
pub(crate) fn uuid(id: &str) -> Result<String, Fault> {
    let (_, letters) = id.split_once('_').ok_or(Fault::Form)?;
    let mut number = 0_u128;
    for letter in letters.bytes() {
        let digit = LETTERS
            .iter()
            .position(|l| *l == letter)
            .ok_or(Fault::Form)?;
        let digit = u128::try_from(digit).map_err(|_| Fault::Form)?;
        number = number
            .checked_mul(32)
            .and_then(|n| n.checked_add(digit))
            .ok_or(Fault::Form)?;
    }
    let hex = format!("{number:032x}");
    let part = |from: usize, to: usize| hex.get(from..to).ok_or(Fault::Form);
    Ok(format!(
        "{}-{}-{}-{}-{}",
        part(0, 8)?,
        part(8, 12)?,
        part(12, 16)?,
        part(16, 20)?,
        part(20, 32)?
    ))
}
