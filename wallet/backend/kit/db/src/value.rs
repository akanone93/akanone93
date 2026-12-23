// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values of fixed length that the database stores and checks.

use bytes::BytesMut;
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
