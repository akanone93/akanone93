// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Queries that are written once and run on the tables that every module has in its own schema.

use crate::Module;

/// The longest text of a shared query, with room for the name of the module.
const ROOM: usize = 8_192;
/// What stands in a shared text for the schema of the module.
const MARK: &[u8] = b"{module}";

/// A module as a type, so that a shared function knows on whose schema it works. Made only by
/// [`module!`](crate::module), in the crate that owns the module.
pub trait Owner: Copy + Send + Sync + 'static {
    /// The module with its schema and roles.
    const MODULE: Module;
}

/// Declares the type that stands for a module. Only the crate that owns the module may do so.
///
/// ```
/// kit_db::module!(
///     /// The module of this crate.
///     pub Sample = "sample"
/// );
/// assert_eq!(<Sample as kit_db::Owner>::MODULE.name(), "sample");
/// ```
#[macro_export]
macro_rules! module {
    ($(#[$doc:meta])* $access:vis $name:ident = $text:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        $access struct $name;

        impl $crate::Owner for $name {
            const MODULE: $crate::Module = $crate::Module::from_parts(
                $text, concat!($text, "_write"), concat!($text, "_read"));
        }
    };
}

/// The text of a shared query for one module, made while the program is built.
#[doc(hidden)]
pub struct SharedText {
    bytes: [u8; ROOM],
    unused: usize,
}

impl SharedText {
    /// Puts the name of the module in every marked place. A text without a mark or without room
    /// does not compile.
    ///
    /// # Panics
    /// While the program is built, for such a text.
    #[must_use]
    pub const fn new(template: &str, module: Module) -> Self {
        let mut bytes = [b' '; ROOM];
        let mut room: &mut [u8] = &mut bytes;
        let mut rest = template.as_bytes();
        let mut marked = false;
        while let Some((first, tail)) = rest.split_first() {
            if let Some(after) = without_mark(rest) {
                marked = true;
                room = put(room, module.name().as_bytes());
                rest = after;
            } else {
                room = put(room, core::slice::from_ref(first));
                rest = tail;
            }
        }
        assert!(marked, "a shared query names the schema as {{module}}");
        let unused = room.len();
        Self { bytes, unused }
    }

    /// The text.
    #[must_use]
    pub const fn as_str(&self) -> &str {
        let (text, _) = self.bytes.split_at(ROOM.saturating_sub(self.unused));
        match core::str::from_utf8(text) {
            Ok(text) => text,
            Err(_) => "",
        }
    }
}

const fn without_mark(text: &[u8]) -> Option<&[u8]> {
    let (mut text, mut mark) = (text, MARK);
    while let Some((wanted, mark_rest)) = mark.split_first() {
        match text.split_first() {
            Some((found, text_rest)) if *found == *wanted => {
                text = text_rest;
                mark = mark_rest;
            }
            _ => return None,
        }
    }
    Some(text)
}

const fn put<'r>(room: &'r mut [u8], bytes: &[u8]) -> &'r mut [u8] {
    let (mut room, mut bytes) = (room, bytes);
    while let Some((byte, rest)) = bytes.split_first() {
        assert!(!room.is_empty(), "the shared query is too long");
        if let Some((place, room_rest)) = room.split_first_mut() {
            *place = *byte;
            room = room_rest;
        } else {
            return &mut [];
        }
        bytes = rest;
    }
    room
}

/// Declares shared queries. They are written like those of [`queries!`](crate::queries), but
/// name the schema as `{module}`, and each becomes a type with the module as its parameter. The
/// list is a function that gives them for one module.
#[macro_export]
macro_rules! shared_queries {
    (
        list = $list:ident;
        $(
            $(#[$doc:meta])*
            $kind:ident $(($rank:literal))? $name:ident = $file:literal:
                ($($param:ty),* $(,)?) -> ($($column:ty),* $(,)?);
        )+
    ) => {
        $(
            $(#[$doc])*
            pub(crate) struct $name<M>(::core::marker::PhantomData<fn() -> M>);

            impl<M: $crate::Owner> $name<M> {
                const TEXT: &'static $crate::SharedText = &$crate::SharedText::new(
                    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $file)),
                    <M as $crate::Owner>::MODULE);
                const PLAN_TEXT: &'static $crate::SharedText = &$crate::SharedText::new(
                    concat!("EXPLAIN (GENERIC_PLAN, COSTS OFF)\n",
                        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $file))),
                    <M as $crate::Owner>::MODULE);
            }

            impl<M: $crate::Owner> $crate::Query for $name<M> {
                type Params<'a> = ($($param,)*);
                type Row = ($($column,)*);
                const NAME: &'static str = stringify!($name);
                const FILE: &'static str = $file;
                const MODULE: $crate::Module = <M as $crate::Owner>::MODULE;
                const KIND: $crate::Kind = $crate::queries!(@kind $kind $($rank)?);
                const SQL: &'static str = Self::TEXT.as_str();
                const PLAN: &'static str = Self::PLAN_TEXT.as_str();
            }
        )+

        /// Every shared query of this crate for one module, for the check against the migrated
        /// database.
        #[must_use]
        pub fn $list<M: $crate::Owner>() -> Vec<$crate::Checked> {
            vec![$($crate::Checked::of::<$name<M>>()),+]
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    crate::module!(Sample = "sample");

    // Verifies: SCR-054, ARC-003.
    #[test]
    fn a_shared_text_names_the_schema_of_its_module_in_every_place() {
        const TEXT: &SharedText = &SharedText::new(
            "SELECT m.id FROM {module}.a AS m JOIN {module}.b ON {modul} LIMIT 1",
            Sample::MODULE,
        );
        assert_eq!(
            TEXT.as_str(),
            "SELECT m.id FROM sample.a AS m JOIN sample.b ON {modul} LIMIT 1"
        );
    }
}
