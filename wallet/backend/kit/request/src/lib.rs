// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The frame of every program: who may call it, on whose behalf, and how often.
//!
//! - [`Part`] and [`permits`]: the call table, from the module map;
//! - [`admit`]: a caller is what its certificate names;
//! - [`Checker`] and [`Passed`]: the pass of a request, which every part checks itself;
//! - [`record`]: the nonce of a pass counts once, in the database of the part that changes;
//! - [`use_pass`], [`use_purpose`], [`record_refusal`]: the records of the watch for them;
//! - [`Purposes`]: what a call without a person may read, and how much of it;
//! - [`Floods`], [`Pool`], [`Outside`], [`Edge`]: what is refused under load;
//! - [`read_body`], [`deadline`], [`page`], [`output`]: input and output;
//! - [`serve`]: the handler between a transport and a module.
//!
//! The network itself stands behind [`Certificate`], [`Registers`] and [`SharedCount`].

mod b64;
#[cfg(feature = "store")]
mod copies;
mod count;
mod edge;
mod followed;
mod handed;
mod handler;
mod input;
mod limits;
mod lists;
pub mod output;
mod pass;
mod passed;
mod peer;
mod pool;
mod purpose;
#[cfg(feature = "store")]
mod recorded;
#[cfg(feature = "store")]
mod register;
mod table;
mod tokens;

pub use b64::{from_base64, to_base64url};
#[cfg(feature = "store")]
pub use copies::{COPIES_MIGRATION, check_with_copies, copy_checks};
pub use count::{Counter, SharedCount, Window};
pub use edge::{Edge, EdgeLimits, SLOWEST_REQUEST};
pub use followed::Followed;
pub use handed::staff_signatures;
pub use handler::{Reply, serve};
pub use input::{Holder, MAX_PAGE, Visible, deadline, found, page, page_size, read_body};
pub use limits::{Asker, Expensive, Floods, RequestLimits};
pub use lists::{
    CheckedList, LONGEST_LIST, ListFault, ListItem, ListKeys, ListOwner, check_list, list_bytes,
    list_of_text, list_text, make_list,
};
#[cfg(feature = "store")]
pub use lists::{last_list, list_checks, write_list};
pub use pass::{
    Checker, LONGEST_AGE, PassFault, Received, Registers, SessionState, Setup, WITHOUT_TOKEN,
    signed_bytes,
};
pub use passed::Passed;
pub use peer::{
    Certificate, Home, LIST_OPERATIONS, LONGEST_CERTIFICATE, Peer, admit, admit_follower,
    admit_itself, admit_teller, network,
};
pub use pool::{Outside, OutsideFault, Pool, Slot, Work};
pub use purpose::{Granted, PurposeRefusal, Purposes, Rule};
#[cfg(feature = "store")]
pub use recorded::{Refused, record_refusal, use_pass, use_purpose};
#[cfg(feature = "store")]
pub use register::{PASS_MIGRATION, UseFault, forget_passes, pass_checks, record};
pub use table::{
    Edge as EdgePart, Part, belongs, edge_reaches, follows_at_edge, hands_on, may_call, passes_on,
    passes_to, permits, registered, relays, senders_to, shares, shares_any,
};
