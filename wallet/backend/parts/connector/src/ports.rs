// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What stands around the module in this program. What nobody gives yet is absent: no key
//! proves a statement, and only the connectors of the release file are reached.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use configuration::sign::{Cell, KeyList};
use connectors::{
    Alarm, Lines, Owner, Ports, Processing, Program, Receiver, Settings, Suite, Trust,
};
use kit_db::{Context, Database, Deadline, Digest, Principal, Request, Trace};
use kit_ids::Random;
use kit_program::alerts::Alerts;
use kit_program::orders::Orders;
use proofs::{Scope, Word as _};
use standing::Live;

use crate::chosen::Told;
use crate::remote::Remote;

/// The longest a piece of work that goes on by itself may take.
const WORK: Duration = Duration::from_secs(10);

pub(crate) struct Absent {
    /// What the release of settings says.
    pub(crate) told: Live<Told>,
    pub(crate) alerts: Alerts,
    pub(crate) database: Database,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) principal: Principal,
    pub(crate) signers: Arc<KeyList>,
    pub(crate) trust: Arc<Trust>,
    /// The connectors of the release file with their programs.
    pub(crate) reached: Vec<Remote>,
    pub(crate) orders: Arc<Orders>,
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

    // The program of the simulator has a name of its own; a program without a place counts as
    // one too. What the manifest says of itself is read beside this.
    fn simulated(&self, program: &str, _: &[&str]) -> bool {
        let mut known = self.reached.iter();
        !known.any(|r| r.expected() == program && !r.is_sample())
    }

    fn processing(&self, _: &str, _: &str, _: &str) -> Processing {
        Processing::Unknown
    }

    fn settings(&self) -> Arc<Settings> {
        self.told.now().settings.clone()
    }

    // A stop order of the connector closes the way at once, and so does not knowing whether
    // there is one (`CNX-038`).
    fn program(&self, connector_id: &str) -> Option<Arc<dyn Program>> {
        let remote = self.reached.iter().find(|r| r.connector == connector_id)?;
        let scope = Scope::Connector(proofs::Text::read(connector_id).ok()?);
        if self.orders.stopped(&scope) != Some(false) {
            return None;
        }
        Some(Arc::new(remote.clone()))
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
    fn alarm(&self, _: &str, what: Alarm) {
        self.alerts.raise(match what {
            Alarm::SenderNotProven => "connectors.SenderNotProven",
            Alarm::ManifestDiffers => "connectors.ManifestDiffers",
            Alarm::PermitRefused => "connectors.PermitRefused",
            Alarm::ContentChanged => "connectors.ContentChanged",
            Alarm::StatementVoid => "connectors.StatementVoid",
            Alarm::Contradiction => "connectors.Contradiction",
            Alarm::FileName => "connectors.FileName",
            Alarm::CredentialUnsigned => "connectors.CredentialUnsigned",
            Alarm::Address => "connectors.Address",
            Alarm::CredentialRefused => "connectors.CredentialRefused",
            Alarm::MessageChanged => "connectors.MessageChanged",
            Alarm::StopNotTold => "connectors.StopNotTold",
        });
    }

    fn suite(&self) -> Option<Arc<dyn Suite>> {
        None
    }

    fn report_keys(&self) -> Vec<[u8; 32]> {
        Vec::new()
    }
}
