// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module over its database, and what every operation of it uses.

use core::fmt;
use core::time::Duration;
use std::sync::Arc;

use kit_db::{Context, Database, Deadline, Digest, Principal, Request, RowId, Trace};
use kit_flow::Boundaries;
use kit_ids::{Clock, Random};

use crate::Ports;
use crate::fault::Fault;
use crate::seal::Keys;

/// How long a change that the module makes on its own may take.
const OWN_CHANGE: Duration = Duration::from_secs(10);

/// The module over its database.
pub struct SupportModule<P> {
    pub(crate) ports: Arc<P>,
    pub(crate) boundaries: Boundaries,
    pub(crate) keys: Keys,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    database: Database,
}

impl<P> fmt::Debug for SupportModule<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SupportModule")
    }
}

impl<P: Ports> SupportModule<P> {
    /// The module with what it needs from other parts.
    ///
    /// `database` signs in as the module does; it keeps what must stay when a request is
    /// refused.
    #[must_use]
    pub fn new(
        ports: Arc<P>,
        keys: Keys,
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        database: Database,
    ) -> Self {
        Self {
            boundaries: Boundaries::default(),
            ports,
            keys,
            clock,
            random,
            database,
        }
    }

    /// Has the step boundaries told to this watch, as the tests that stop the program do.
    pub fn watched_by(&mut self, boundaries: Boundaries) {
        self.boundaries = boundaries;
    }

    /// Connections of the module for a change of its own, apart from that of the caller.
    pub(crate) fn own_context(&self, principal: &str, about: RowId) -> Result<Context, Fault> {
        let hash =
            <[u8; 32]>::try_from(self.keys.hash(principal)).map_err(|_| Fault::Damaged("hash"))?;
        let request = Request {
            trace: Trace::new(*about.as_bytes()),
            hash: Digest::new(hash),
            principal: Principal::parse(principal).map_err(|_| Fault::Damaged("principal"))?,
        };
        let deadline = Deadline::after(OWN_CHANGE);
        Ok(Context::new(&self.database, deadline, request))
    }

    /// A random ID of a row in the form of a UUID of version 4.
    pub(crate) fn new_row(&self) -> RowId {
        let mut bytes = [0_u8; 16];
        self.random.fill(&mut bytes);
        let number = u128::from_be_bytes(bytes);
        let number = number & !(0xf << 76) | (0x4 << 76);
        let number = number & !(0x3 << 62) | (0x2 << 62);
        RowId::new(number.to_be_bytes())
    }
}
