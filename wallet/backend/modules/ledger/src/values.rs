// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values of the interface as the columns hold them, and back. What does not have its form when
//! it is read is a damage, never a default.

use core::fmt::Write as _;

use kit_contract::{Code, EntityRef, Hash};
use kit_db::RowId;
use kit_ids::{BusinessDate, HoldId, IdError, Instant, JournalId, LedgerAccountId, MovementId};
use kit_money::{Currency, Money};

use crate::Fault;

/// An ID that is the key of a row.
pub(crate) trait Key: Sized {
    fn row(self) -> RowId;
    fn read(row: RowId) -> Result<Self, Fault>;
}

macro_rules! keys {
    ($($id:ident $what:literal)+) => {$(
        impl Key for $id {
            fn row(self) -> RowId {
                RowId::new(self.to_bytes())
            }

            fn read(row: RowId) -> Result<Self, Fault> {
                Self::from_bytes(*row.as_bytes()).map_err(|_: IdError| Fault::Damaged($what))
            }
        }
    )+};
}

keys! {
    LedgerAccountId "account ID"
    JournalId "journal ID"
    HoldId "hold ID"
    MovementId "movement ID"
}

pub(crate) fn currency(code: &str) -> Result<Currency, Fault> {
    Currency::parse(code)
        .or_else(|_| Currency::parse_points(code))
        .map_err(|_| Fault::Damaged("currency"))
}

pub(crate) fn money(code: &str, minor_units: i64) -> Result<Money, Fault> {
    Ok(Money::new(currency(code)?, minor_units))
}

pub(crate) fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

/// A digest as the interface writes it: 64 hexadecimal digits.
pub(crate) fn hash(digest: &[u8]) -> Result<Hash, Fault> {
    let mut text = String::new();
    for byte in digest {
        write!(text, "{byte:02x}").map_err(|_| Fault::Damaged("digest"))?;
    }
    Hash::parse(&text).map_err(|_| Fault::Damaged("digest"))
}

pub(crate) fn entity(text: &str) -> Result<EntityRef, Fault> {
    EntityRef::parse(text).map_err(|_| Fault::Damaged("owner"))
}

pub(crate) fn date(text: &str) -> Result<BusinessDate, Fault> {
    BusinessDate::parse(text).map_err(|_| Fault::Damaged("date"))
}

pub(crate) fn instant(millis: i64) -> Result<Instant, Fault> {
    Instant::from_unix_millis(millis).map_err(|_| Fault::Damaged("instant"))
}

/// A number that is never below zero.
pub(crate) fn count(number: i64) -> Result<u64, Fault> {
    u64::try_from(number).map_err(|_| Fault::Damaged("count"))
}

/// The value of a code that a column holds.
pub(crate) fn known<T>(found: Option<T>) -> Result<T, Fault> {
    found.ok_or(Fault::Damaged("state"))
}
