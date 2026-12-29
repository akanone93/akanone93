// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Ports without another side. Each is written with one of these macros, so that the register
//! of ports (`registers/parts/ports.tsv`) can be compared with the source: it lists every one
//! of them, and none may be added to it without a decision.

/// Functions of a port that nobody serves yet: each refuses with this end.
macro_rules! absent {
    ($end:expr => $($name:ident($($given:ty),*) -> $answer:ty;)+) => {
        $(
            fn $name(&self, $(_: $given),*) -> impl Future<Output = $answer> + Send {
                core::future::ready($end)
            }
        )+
    };
}

/// The same for a port that hands out boxed futures: `$boxed` is their type with the
/// lifetime `'a` of all that is borrowed.
macro_rules! absent_boxed {
    ($end:expr => $($name:ident($($given:ty),*) -> $boxed:ty;)+) => {
        $(
            fn $name<'a>(&'a self, $(_: $given),*) -> $boxed {
                Box::pin(core::future::ready($end))
            }
        )+
    };
}

pub(crate) use {absent, absent_boxed};
