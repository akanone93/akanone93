// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a part did, as records in a chain that goes to the watch (proofs §11.2), and the security
//! signals among them (security §5).
//!
//! - [`Journal`]: the one call that writes a record, in the transaction of what it records;
//! - [`Courier`]: hands the chains to the watch in order, and the signed mark of the instance;
//! - [`Forwarder`]: hands the signals to the monitoring of the institution, as OCSF over syslog.
//!
//! The network stands behind [`WatchLink`], [`MarkSigner`] and [`MonitoringTarget`].
//!
//! A record holds IDs, codes, sizes, times and hashes. A value of a person or a secret has no way
//! into it:
//!
//! ```
//! // Verifies: PRF-012, SCR-160.
//! let record = kit_record::Record::new(kit_record::Kind::Call, kit_record::Op::job("a.run"));
//! let record = record.size(1);
//! ```
//!
//! ```compile_fail,E0308
//! // Verifies: PRF-012, SCR-161.
//! let record = kit_record::Record::new(kit_record::Kind::Call, kit_record::Op::job("a.run"));
//! let record = record.subject(kit_class::Personal::new("Abebe"));
//! ```
//!
//! ```compile_fail,E0308
//! // Verifies: PRF-012.
//! let record = kit_record::Record::new(kit_record::Kind::Call, kit_record::Op::job("a.run"));
//! let record = record.subject(String::from("4111111111111111"));
//! ```
//!
//! ```compile_fail,E0308
//! // Verifies: PRF-012.
//! let op = kit_record::Op::job(String::from("Abebe").as_str());
//! let record = kit_record::Record::new(kit_record::Kind::Call, op);
//! ```

mod courier;
mod entry;
mod field;
mod forward;
mod journal;
mod ocsf;
mod record;
mod signal;
mod store;

pub use courier::{Courier, DeliveryFault, LinkFault, Mark, MarkSigner, WatchLink};
pub use entry::{Entry, EntryFault};
pub use field::Told;
pub use forward::{ForwardFault, Forwarder, MonitoringTarget};
pub use journal::{Journal, RECORD_MIGRATION, forget_records};
pub use ocsf::frame;
pub use record::{AddressKey, Keyed, Kind, MOST_SUBJECTS, Op, Peer, Purpose, Record};
pub use signal::{Severity, Signal};
pub use store::record_checks;
