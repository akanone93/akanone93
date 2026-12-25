// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a part of the edge refuses before any other part is called (`SCR-140`): too many
//! connections of one address, a header or body that is too large, and a request that is not
//! complete after 10 s.

use std::future::Future;
use std::time::Duration;

use kit_errors::GeneralError;
use tokio::time::timeout;

use crate::pool::{Pool, Slot, Work};

/// The time in which a request must be complete.
pub const SLOWEST_REQUEST: Duration = Duration::from_secs(10);

/// The limits of one program of the edge.
#[derive(Clone, Copy, Debug)]
pub struct EdgeLimits {
    /// The most connections of the program.
    pub connections: u32,
    /// The most connections of one address.
    pub per_address: u32,
    /// The largest header in bytes.
    pub header: usize,
    /// The largest body in bytes (`api.maxBodySize`).
    pub body: usize,
}

/// The door of a program of the edge.
pub struct Edge {
    limits: EdgeLimits,
    connections: Pool,
}

impl Edge {
    /// Nothing for limits that let one address take every connection.
    #[must_use]
    pub fn new(limits: EdgeLimits) -> Option<Self> {
        let connections = Pool::new(limits.connections, limits.per_address)?;
        Some(Self {
            limits,
            connections,
        })
    }

    /// Accepts a connection; it counts until the slot is dropped.
    ///
    /// # Errors
    /// `WLT-0009`.
    pub fn connect(&self, address: &str) -> Result<Slot, GeneralError> {
        self.connections.enter(address, Work::SignIn)
    }

    /// Refuses a header or body by its stated or received size, before it is read further.
    ///
    /// # Errors
    /// `WLT-0002`.
    pub const fn size(&self, header: usize, body: usize) -> Result<(), GeneralError> {
        if header > self.limits.header || body > self.limits.body {
            Err(GeneralError::InvalidRequest { field: "request" })
        } else {
            Ok(())
        }
    }

    /// Waits for a request to arrive; after 10 s the reading is dropped, which closes it.
    ///
    /// # Errors
    /// `WLT-0011`.
    pub async fn arrive<T>(&self, reading: impl Future<Output = T>) -> Result<T, GeneralError> {
        timeout(SLOWEST_REQUEST, reading)
            .await
            .map_err(|_| GeneralError::DeadlineExceeded)
    }
}
