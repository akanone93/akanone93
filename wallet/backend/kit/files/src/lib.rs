// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Files in an object store of the S3 form. A file is sealed before it leaves the program, and
//! its name in the store is made here from random values (W-0039).
//!
//! No function takes a transaction: a call goes over the network (`ARC-024`).

mod http1;
mod keys;
mod s3;
mod store;

pub use keys::{Access, KeyFault, SealingKeys};
pub use s3::{S3, Transport};
pub use store::{Area, Fault, Files, Limits, Reference};
