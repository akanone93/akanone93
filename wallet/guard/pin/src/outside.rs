// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the service needs from outside: the key service, the guard, a clock and random values.
//! A test gives its own.

use std::future::Future;
use std::time::{SystemTime, UNIX_EPOCH};

use aws_lc_rs::rand;
use proofs::{Instant, PartyId, PinWay, Text};
use zeroize::Zeroizing;

/// The key service. A private or secret key never leaves it.
pub trait KeyService: Send + Sync {
    /// The key agreement with the key for envelopes (K-05) of this name: the first coordinate of
    /// the common point. A point that is not on the curve is [`KeyFault::Refused`].
    fn agree(
        &self,
        key: &Text,
        point: &[u8; 65],
    ) -> impl Future<Output = Result<Zeroizing<[u8; 32]>, KeyFault>> + Send;

    /// HMAC-SHA-256 with the verifier key (K-06) of this name.
    fn keyed_hash(
        &self,
        key: &Text,
        input: &[u8],
    ) -> impl Future<Output = Result<[u8; 32], KeyFault>> + Send;

    /// ES256 with the key for PIN proofs (K-07) of this name: two numbers of 32 bytes.
    fn sign(
        &self,
        key: &Text,
        bytes: &[u8],
    ) -> impl Future<Output = Result<[u8; 64], KeyFault>> + Send;
}

/// Why the key service gave no result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyFault {
    /// It did not answer, or not in time.
    NotAvailable,
    /// It refused the input.
    Refused,
}

/// The guard, as far as this service speaks to it.
pub trait Guard: Send + Sync {
    /// Tells the guard that a PIN was set (`guard.ReportPinSet`). Only `Ok` counts as confirmed;
    /// the same report may arrive again.
    fn report_pin_set(
        &self,
        report: &PinReport,
    ) -> impl Future<Output = Result<(), NotConfirmed>> + Send;
}

/// The guard has not confirmed a report. It is sent again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotConfirmed;

/// A PIN was set.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PinReport {
    /// The person.
    pub party: PartyId,
    /// When.
    pub set_at: Instant,
    /// How.
    pub way: PinWay,
}

/// Time and random values.
pub trait Source: Send + Sync {
    /// The present time.
    ///
    /// # Errors
    /// [`NoSource`] if the clock gives none; every call is then refused.
    fn now(&self) -> Result<Instant, NoSource>;

    /// Fills the bytes with random values.
    ///
    /// # Errors
    /// [`NoSource`] if the generator gives none; nothing may then be made from the bytes.
    fn fill(&self, bytes: &mut [u8]) -> Result<(), NoSource>;
}

/// The clock or the random generator has failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoSource;

/// Clock and random generator of the machine.
#[derive(Clone, Copy, Default, Debug)]
pub struct Machine;

impl Source for Machine {
    #[expect(
        clippy::disallowed_methods,
        reason = "the one place where this program reads the clock"
    )]
    fn now(&self) -> Result<Instant, NoSource> {
        let passed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| NoSource)?;
        let millis = u64::try_from(passed.as_millis()).map_err(|_| NoSource)?;
        Instant::from_millis(millis).map_err(|_| NoSource)
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the one place where this program takes random values"
    )]
    fn fill(&self, bytes: &mut [u8]) -> Result<(), NoSource> {
        rand::fill(bytes).map_err(|_| NoSource)
    }
}
