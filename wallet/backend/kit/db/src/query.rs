// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Queries whose text is fixed when the program is built.

use tokio_postgres::Row;
use tokio_postgres::types::{FromSql, ToSql, Type};

/// A module with its schema and its two roles. Made only by [`queries!`](crate::queries).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Module {
    name: &'static str,
    write_role: &'static str,
    read_role: &'static str,
}

impl Module {
    #[doc(hidden)]
    #[must_use]
    pub const fn from_parts(
        name: &'static str,
        write_role: &'static str,
        read_role: &'static str,
    ) -> Self {
        Self {
            name,
            write_role,
            read_role,
        }
    }

    /// The name of the module and of its schema.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.name
    }

    pub(crate) const fn write_role(self) -> &'static str {
        self.write_role
    }

    pub(crate) const fn read_role(self) -> &'static str {
        self.read_role
    }
}

/// What a query does. A query of one kind cannot be run as another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Reads and locks nothing.
    Read,
    /// Adds, changes or removes rows.
    Write,
    /// Locks rows by their keys. The number is the place of the table in the fixed order of
    /// locks of its module: a transaction locks tables with a lower number first.
    Lock(u16),
    /// Changes at most a fixed number of rows that nobody else holds, and never waits for one.
    /// Only the first locking query of a transaction can be of this kind.
    Take,
}

/// One statement with bound parameters. The text is a constant, so a text that is put together
/// while the program runs does not compile:
///
/// ```compile_fail,E0015
/// struct Sweep;
/// impl kit_db::Query for Sweep {
///     type Params<'a> = ();
///     type Row = ();
///     const NAME: &'static str = "Sweep";
///     const FILE: &'static str = "queries/sweep.sql";
///     const MODULE: kit_db::Module = kit_db::Module::from_parts("a", "a_write", "a_read");
///     const KIND: kit_db::Kind = kit_db::Kind::Write;
///     const SQL: &'static str = String::from("DELETE FROM a.items").leak();
///     const PLAN: &'static str = "";
/// }
/// ```
///
/// The same with a fixed text compiles:
///
/// ```
/// struct Sweep;
/// impl kit_db::Query for Sweep {
///     type Params<'a> = ();
///     type Row = ();
///     const NAME: &'static str = "Sweep";
///     const FILE: &'static str = "queries/sweep.sql";
///     const MODULE: kit_db::Module = kit_db::Module::from_parts("a", "a_write", "a_read");
///     const KIND: kit_db::Kind = kit_db::Kind::Write;
///     const SQL: &'static str = "DELETE FROM a.items";
///     const PLAN: &'static str = "";
/// }
/// ```
pub trait Query: 'static {
    /// The values bound to `$1`, `$2` and so on: a tuple.
    type Params<'a>: Params;
    /// The columns of a row of the answer: a tuple, `()` for none.
    type Row: FromRow;
    /// The name of the query for errors and findings.
    const NAME: &'static str;
    /// The file that holds the text, from the folder of the crate.
    const FILE: &'static str;
    /// The module whose role runs the query.
    const MODULE: Module;
    /// What the query does.
    const KIND: Kind;
    /// The text.
    const SQL: &'static str;
    /// The text that asks for the plan of the query without running it.
    const PLAN: &'static str;
}

/// Values that can be bound to a query. Implemented for tuples.
pub trait Params: Sync {
    #[doc(hidden)]
    fn accepts(types: &[Type]) -> bool;
    #[doc(hidden)]
    fn list(&self) -> Vec<&(dyn ToSql + Sync)>;
}

/// A form that a row of an answer can take. Implemented for tuples.
pub trait FromRow: Send + Sized {
    #[doc(hidden)]
    fn accepts(types: &[Type]) -> bool;
    #[doc(hidden)]
    fn read(row: &Row) -> Result<Self, tokio_postgres::Error>;
}

macro_rules! tuples {
    ($($length:literal: $($name:ident $place:tt),*;)+) => {
        $(
            impl<$($name: ToSql + Sync),*> Params for ($($name,)*) {
                fn accepts(types: &[Type]) -> bool {
                    matches!(types, [$($name),*] if true $(&& <$name as ToSql>::accepts($name))*)
                }

                fn list(&self) -> Vec<&(dyn ToSql + Sync)> {
                    vec![$(&self.$place),*]
                }
            }

            impl<$($name: for<'r> FromSql<'r> + Send),*> FromRow for ($($name,)*) {
                fn accepts(types: &[Type]) -> bool {
                    matches!(types, [$($name),*]
                        if true $(&& <$name as FromSql<'_>>::accepts($name))*)
                }

                fn read(row: &Row) -> Result<Self, tokio_postgres::Error> {
                    let _ = row;
                    Ok(($(row.try_get::<_, $name>($place)?,)*))
                }
            }
        )+
    };
}

#[expect(
    non_snake_case,
    reason = "the names of the types also name the places of their columns"
)]
mod tuples {
    use super::{FromRow, FromSql, Params, Row, ToSql, Type};

    tuples! {
        0: ;
        1: A 0;
        2: A 0, B 1;
        3: A 0, B 1, C 2;
        4: A 0, B 1, C 2, D 3;
        5: A 0, B 1, C 2, D 3, E 4;
        6: A 0, B 1, C 2, D 3, E 4, F 5;
        7: A 0, B 1, C 2, D 3, E 4, F 5, G 6;
        8: A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7;
        9: A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8;
        10: A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9;
        11: A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10;
        12: A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11;
        13: A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12;
        14: A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13;
        15: A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14;
        16: A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11, M 12, N 13, O 14, P 15;
    }
}

/// Declares the queries of one module from the files in its folder `queries`, and a list of all
/// of them for [`check_queries`](crate::check_queries), which a test of the module must call.
///
/// ```text
/// kit_db::queries! {
///     module = "sample", list = ALL;
///     /// Finds an item by its key.
///     read FindItem = "queries/find_item.sql": (RowId) -> (String, i64);
///     /// Adds an item.
///     write AddItem = "queries/add_item.sql": (RowId, &'a str, i64) -> ();
///     /// Locks items by their keys, tables with a lower number first.
///     lock(20) LockItems = "queries/lock_items.sql": (&'a [RowId]) -> (RowId, i64);
/// }
/// ```
#[macro_export]
macro_rules! queries {
    (
        module = $module:literal, list = $list:ident;
        $(
            $(#[$doc:meta])*
            $kind:ident $(($rank:literal))? $name:ident = $file:literal:
                ($($param:ty),* $(,)?) -> ($($column:ty),* $(,)?);
        )+
    ) => {
        $(
            $(#[$doc])*
            pub(crate) struct $name;

            impl $crate::Query for $name {
                type Params<'a> = ($($param,)*);
                type Row = ($($column,)*);
                const NAME: &'static str = stringify!($name);
                const FILE: &'static str = $file;
                const MODULE: $crate::Module = $crate::Module::from_parts(
                    $module, concat!($module, "_write"), concat!($module, "_read"));
                const KIND: $crate::Kind = $crate::queries!(@kind $kind $($rank)?);
                const SQL: &'static str =
                    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $file));
                const PLAN: &'static str = concat!(
                    "EXPLAIN (GENERIC_PLAN, COSTS OFF)\n",
                    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $file)));
            }
        )+

        /// Every query of the module, for the check against the migrated database.
        pub(crate) const $list: &[$crate::Checked] = &[$($crate::Checked::of::<$name>()),+];
    };
    (@kind read) => { $crate::Kind::Read };
    (@kind write) => { $crate::Kind::Write };
    (@kind take) => { $crate::Kind::Take };
    (@kind lock $rank:literal) => { $crate::Kind::Lock($rank) };
}
