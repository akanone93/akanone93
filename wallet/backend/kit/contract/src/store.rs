// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The database that an implementation of an interface needs from its caller.

/// The types with which a caller lends its database to an implementation: a context to read or
/// to act, and an open transaction to write. A module that is implemented with `kit-db` names
/// [`DbStore`]; a fake takes any store, so that its suite runs without a database and the same
/// fake can stand in for the module inside a real transaction.
pub trait Store: Send + Sync + 'static {
    /// What an operation that reads or acts gets.
    type Context: Send;
    /// What an operation that writes gets: the open transaction of its caller, so that both
    /// change something together or not at all.
    type Transaction<'env>: Send;
}

/// No database: for fakes that are asked alone.
#[derive(Clone, Copy, Debug)]
pub struct NoStore;

impl Store for NoStore {
    type Context = ();
    type Transaction<'env> = ();
}

/// The database of `kit-db`.
#[cfg(feature = "database")]
#[derive(Clone, Copy, Debug)]
pub struct DbStore;

#[cfg(feature = "database")]
impl Store for DbStore {
    type Context = kit_db::Context;
    type Transaction<'env> = kit_db::Tx<'env>;
}
