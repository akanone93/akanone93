// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What stands around the module in this program. What nobody gives yet is absent: no key
//! proves a release or a statement, and nothing is reached.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use configuration::sign::{Cell, KeyList};
use connectors::{
    Alarm, Lines, Owner, Ports, Processing, Program, Receiver, Settings, Suite, Trust,
};
use kit_db::{Context, Database, Deadline, Digest, Principal, Request, Trace};
use kit_ids::Random;

/// The longest a piece of work that goes on by itself may take.
const WORK: Duration = Duration::from_secs(10);

pub(crate) struct Absent {
    pub(crate) database: Database,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) principal: Principal,
    pub(crate) signers: Arc<KeyList>,
    pub(crate) trust: Arc<Trust>,
}

/// A list of keys without a key: nothing is signed by anybody.
pub(crate) fn nobody(cell: Cell) -> KeyList {
    KeyList {
        cell,
        keys: BTreeMap::new(),
        release_line: Vec::new(),
        loosen_wait: Duration::MAX,
    }
}

impl Ports for Absent {
    fn signers(&self) -> Arc<dyn configuration::sign::Trust> {
        self.signers.clone()
    }

    fn text_complete(&self, _: &str) -> bool {
        false
    }

    // What cannot be told apart from a simulator counts as one, which `live` refuses.
    fn simulated(&self, _: &str, _: &[&str]) -> bool {
        true
    }

    fn processing(&self, _: &str, _: &str, _: &str) -> Processing {
        Processing::Unknown
    }

    fn settings(&self) -> Arc<Settings> {
        Arc::new(Settings::default())
    }

    fn program(&self, _: &str) -> Option<Arc<dyn Program>> {
        None
    }

    fn owner(&self, _: &str) -> Option<Arc<dyn Owner>> {
        None
    }

    fn receiver(&self, _: &str) -> Option<Arc<dyn Receiver>> {
        None
    }

    fn lines(&self, _: &str) -> Option<Arc<dyn Lines>> {
        None
    }

    fn trust(&self) -> Arc<Trust> {
        self.trust.clone()
    }

    fn calendar(&self, _: &str) -> Option<Arc<serde_json::Value>> {
        None
    }

    fn context(&self) -> Context {
        let mut trace = [0; 16];
        self.random.fill(&mut trace);
        let request = Request {
            trace: Trace::new(trace),
            hash: Digest::new([0; 32]),
            principal: self.principal.clone(),
        };
        Context::new(&self.database, Deadline::after(WORK), request)
    }

    // No alert channel yet; the module records what happened.
    fn alarm(&self, _: &str, _: Alarm) {}

    fn suite(&self) -> Option<Arc<dyn Suite>> {
        None
    }

    fn report_keys(&self) -> Vec<[u8; 32]> {
        Vec::new()
    }
}
