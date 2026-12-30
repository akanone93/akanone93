// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values of fixed length that the database stores and checks.

use std::time::Duration;

use bytes::BytesMut;
use kit_money::Instant;
use tokio_postgres::types::{FromSql, IsNull, ToSql, Type, to_sql_checked};

type AnyError = Box<dyn std::error::Error + Sync + Send>;

macro_rules! fixed_bytes {
    ($(#[$doc:meta])* $name:ident, $length:literal, $column:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name([u8; $length]);

        impl $name {
            /// The value with these bytes.
            #[must_use]
            pub const fn new(bytes: [u8; $length]) -> Self {
                Self(bytes)
            }

            /// The bytes in the order in which the database compares them.
            #[must_use]
            pub const fn as_bytes(&self) -> &[u8; $length] {
                &self.0
            }
        }

        impl ToSql for $name {
            fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, AnyError> {
                out.extend_from_slice(&self.0);
                Ok(IsNull::No)
            }

            fn accepts(column: &Type) -> bool {
                *column == Type::$column
            }

            to_sql_checked!();
        }

        impl<'a> FromSql<'a> for $name {
            fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, AnyError> {
                Ok(Self(raw.try_into()?))
            }

            fn accepts(column: &Type) -> bool {
                *column == Type::$column
            }
        }
    };
}

fixed_bytes! {
    /// The key of a row in a column of type `uuid`: the 128 bits of an entity ID. Its order is
    /// the order of the ID as text and of the database.
    RowId, 16, UUID
}

fixed_bytes! {
    /// A SHA-256 hash in a column of type `bytea`. Another length is refused when it is read.
    Digest, 32, BYTEA
}

fixed_bytes! {
    /// The trace ID of a request in a column of type `bytea`.
    Trace, 16, BYTEA
}

/// A moment in a column of type `timestamptz`, in whole milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct At(pub Instant);

impl At {
    /// The moment this much later. Beyond the last moment of the program it is that one.
    #[must_use]
    pub fn later(self, time: Duration) -> Self {
        self.moved(i64::try_from(time.as_millis()).unwrap_or(i64::MAX))
    }

    /// The moment this much earlier. Before the first moment of the program it is that one.
    #[must_use]
    pub fn earlier(self, time: Duration) -> Self {
        self.moved(i64::try_from(time.as_millis()).map_or(i64::MIN, i64::saturating_neg))
    }

    fn moved(self, millis: i64) -> Self {
        let wanted = self.0.unix_millis().saturating_add(millis);
        // The range in which every moment has its form with a year of four digits.
        let wanted = wanted.clamp(FIRST_MOMENT, LAST_MOMENT);
        Self(Instant::from_unix_millis(wanted).unwrap_or(self.0))
    }
}

/// 0001-01-01 and the end of 9999, in milliseconds after 1970-01-01.
const FIRST_MOMENT: i64 = -62_135_596_800_000;
const LAST_MOMENT: i64 = 253_402_300_799_999;

/// The start of the count of the server, 2000-01-01, in milliseconds after 1970-01-01.
const SERVER_START: i64 = 946_684_800_000;

impl ToSql for At {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, AnyError> {
        let micros = self
            .0
            .unix_millis()
            .checked_sub(SERVER_START)
            .and_then(|millis| millis.checked_mul(1000))
            .ok_or("the moment is outside the range of the database")?;
        out.extend_from_slice(&micros.to_be_bytes());
        Ok(IsNull::No)
    }

    fn accepts(column: &Type) -> bool {
        *column == Type::TIMESTAMPTZ
    }

    to_sql_checked!();
}

impl<'a> FromSql<'a> for At {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, AnyError> {
        let millis = i64::from_be_bytes(raw.try_into()?)
            .div_euclid(1000)
            .checked_add(SERVER_START)
            .ok_or("the moment is outside the range of the program")?;
        Ok(Self(Instant::from_unix_millis(millis)?))
    }

    fn accepts(column: &Type) -> bool {
        *column == Type::TIMESTAMPTZ
    }
}
