// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values between the database and the messages.

use kit_contract::UuidText;
use kit_db::RowId;

use crate::fault::Fault;

/// The usual text form of 16 bytes.
pub(crate) fn uuid(bytes: [u8; 16]) -> Result<UuidText, Fault> {
    let hex = format!("{:032x}", u128::from_be_bytes(bytes));
    let part = |from, to| hex.get(from..to).ok_or(Fault::Damaged("uuid"));
    let text = format!(
        "{}-{}-{}-{}-{}",
        part(0, 8)?,
        part(8, 12)?,
        part(12, 16)?,
        part(16, 20)?,
        part(20, 32)?
    );
    UuidText::parse(&text).map_err(|_| Fault::Damaged("uuid"))
}

/// The key of the row with this UUID.
pub(crate) fn row(id: &str) -> Result<RowId, Fault> {
    let digits: String = id.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).map_err(|_| Fault::Damaged("uuid"))?;
    Ok(RowId::new(number.to_be_bytes()))
}

pub(crate) fn code(text: &str) -> Result<kit_contract::Code, Fault> {
    kit_contract::Code::parse(text).map_err(|_| Fault::Damaged("code"))
}
