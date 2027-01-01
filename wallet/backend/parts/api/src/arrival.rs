// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What goes into `api` and what comes out of it.

use std::sync::Arc;
use std::time::Duration;

use kit_contract::{Assurance, Caller, Channel, Operation};
use kit_errors::GeneralError;
use kit_ids::Random;
use kit_request::{Registers, Setup};
use proofs::Keys;

use crate::assertion::{Registered, Request};
use crate::sealed::{AnswerKey, Inner};

/// What `api` knows from the configuration of its cell.
#[derive(Clone, Debug)]
pub struct Config {
    /// Cell, environment, identities of `identity` and `staff`, clock tolerance.
    pub setup: Setup,
    /// What the cell has registered with the platform.
    pub platform: Registered,
    /// A level that is demanded of every call in addition; it only raises.
    pub floor: Assurance,
    /// The operations that the pages of USSD may call. Empty refuses every one.
    pub ussd: Vec<String>,
    /// The largest call (`api.maxBodySize`).
    pub most: usize,
    /// How long after the call a refusal that must not be told apart leaves; at least 100 ms.
    pub refusal_floor: Duration,
}

/// How a call came.
#[derive(Clone, Copy)]
pub enum Arrival<'a> {
    /// Sealed, through the gateway of the platform.
    Gateway {
        /// The assertion.
        assertion: &'a str,
        /// The request as it arrived.
        request: Request<'a>,
    },
    /// Sealed, to the second address: the same bytes without an assertion.
    Second {
        /// The body.
        body: &'a [u8],
    },
    /// Not sealed, from the USSD server of the platform. The transport has checked its
    /// certificate.
    Ussd {
        /// The assertion.
        assertion: &'a str,
        /// The request as it arrived.
        request: Request<'a>,
    },
}

/// The keys of session tokens now. Their owners exchange them while the program runs.
pub type TokenKeys = Box<dyn Fn() -> Option<Arc<Keys>> + Send + Sync>;

/// A call that may go on to the part that acts, which checks the pass again.
pub struct Forward {
    /// The operation of the pass.
    pub operation: &'static Operation,
    /// Pass, content and what travels with them.
    pub inner: Inner,
    /// The role of the person; nothing for a pass without a token.
    pub role: Option<Caller>,
    /// The thumbprint of the phone key, by which a phone is counted.
    pub phone: Option<String>,
    /// Whether a person is signed in.
    pub signed_in: bool,
    /// The level of the device.
    pub level: Assurance,
    /// The device ID of the platform; nothing on the second address.
    pub device: Option<String>,
    /// The channel.
    pub channel: Channel,
    /// Whether the call came by the second address, where the reduced caps apply.
    pub reduced_caps: bool,
    /// The assertion, for the part that acts on USSD.
    pub assertion: Option<String>,
    /// The key of the answer; nothing on USSD, where the connection binds it.
    pub answer: Option<AnswerKey>,
}

impl core::fmt::Debug for Forward {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Forward({})", self.operation.full_name)
    }
}

/// A call that goes no further.
#[derive(Debug)]
pub struct Refused {
    /// For the records; the caller learns it only inside a sealed answer.
    pub code: GeneralError,
    /// What goes back on a sealed way; empty on USSD.
    pub body: Vec<u8>,
}

/// What is kept from the outside.
pub struct Outer<K, S> {
    /// The published key set of the platform.
    pub platform_keys: K,
    /// The store that all instances share.
    pub shared: S,
    /// The keys that sign session tokens, as they are now; nothing refuses every token.
    pub token_keys: TokenKeys,
    /// Sessions and keys of phones.
    pub registers: Arc<dyn Registers>,
    /// The declarations of all operations.
    pub operations: Vec<&'static Operation>,
    /// The source of random bytes.
    pub random: Arc<dyn Random>,
}
