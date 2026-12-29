// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The ways out of the module besides the owners of actions and queues: the watch and the
//! alarms. Each is a trait, so that the program chooses what stands behind it.

use core::future::Future;

use crate::peers::Down;

/// One entry of the audit log as it is sent: `bytes` are what the hash is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Its number in the chain.
    pub seq: u64,
    /// Its hash.
    pub hash: Vec<u8>,
    /// The entry in its canonical written form. It holds IDs and codes only.
    pub bytes: Vec<u8>,
}

/// The archive of the watch, outside this cell (`OPS-071`).
pub trait Watch: Send + Sync {
    /// Stores the records, the last of which is the head of the chain. Storing one again
    /// changes nothing.
    fn store(&self, records: &[Record]) -> impl Future<Output = Result<(), Down>> + Send;
}

/// Alarms to the person on duty.
pub trait Alarms: Send + Sync {
    /// Raises the alarm of this code about this thing, which is an ID or a code.
    fn raise(&self, code: &'static str, subject: &str);
}
