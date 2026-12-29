// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every module of this program has around it, and how it alerts its staff.

use std::sync::Arc;
use std::time::Duration;

use kit_contract::Module;
use kit_ids::{Clock as _, InstitutionId, Random, SystemClock};
use kit_program::part::lines;
use kit_telemetry::{Event, Field, Logger, Trace};

use crate::chosen::House;
use crate::net::Net;

/// The other parts, the institution and the alerts of one module.
pub(crate) struct Around {
    pub(crate) net: Arc<Net>,
    pub(crate) house: House,
    pub(crate) alerts: Alerts,
}

/// Alerts as lines of the log, from which the operation of the cell raises them. A line holds
/// a fixed word and never a person.
#[derive(Clone)]
pub(crate) struct Alerts {
    logger: Logger,
    random: Arc<dyn Random>,
}

impl Alerts {
    pub(crate) fn new(module: Module, institution: InstitutionId, random: Arc<dyn Random>) -> Self {
        Self {
            logger: Logger::new(module, institution, lines()),
            random,
        }
    }

    /// Something that staff has to look at.
    pub(crate) fn raise(&self, about: &'static str) {
        self.tell(Event::AlertRaised, &[Field::about(about)]);
    }

    /// A job that did not do its work.
    pub(crate) fn failed(&self, job: &'static str) {
        self.tell(Event::JobFailed, &[Field::about(job)]);
    }

    /// A job whose last success is older than it may be.
    pub(crate) fn late(&self, job: &'static str, since: Duration) {
        self.tell(Event::JobLate, &[Field::about(job), Field::took(since)]);
    }

    fn tell(&self, event: Event, fields: &[Field]) {
        let trace = Trace::at_edge(self.random.as_ref());
        self.logger.log(SystemClock.now(), &trace, event, fields);
    }
}
