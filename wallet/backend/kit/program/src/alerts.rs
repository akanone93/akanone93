// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How a program alerts its staff.

use std::sync::Arc;
use std::time::Duration;

use kit_contract::Module;
use kit_ids::{Clock as _, InstitutionId, Random, SystemClock};
use kit_telemetry::{Event, Field, Logger, Sink, Trace};

/// Alerts as lines of the log, from which the operation of the cell raises them. A line holds
/// words that the program fixes and never a person.
#[derive(Clone)]
pub struct Alerts {
    logger: Logger,
    random: Arc<dyn Random>,
}

impl Alerts {
    /// The alerts of one module, which go to `lines`.
    #[must_use]
    pub fn new(
        module: Module,
        institution: InstitutionId,
        random: Arc<dyn Random>,
        lines: Arc<dyn Sink>,
    ) -> Self {
        Self {
            logger: Logger::new(module, institution, lines),
            random,
        }
    }

    /// Something that staff has to look at.
    pub fn raise(&self, about: &'static str) {
        self.tell(Event::AlertRaised, &[Field::about(about)]);
    }

    /// A job that did not do its work.
    pub fn failed(&self, job: &'static str) {
        self.tell(Event::JobFailed, &[Field::about(job)]);
    }

    /// A job whose last success is older than it may be, and what customers notice.
    pub fn late(&self, job: &'static str, effect: &'static str, since: Duration) {
        let fields = [Field::about(job), Field::effect(effect), Field::took(since)];
        self.tell(Event::JobLate, &fields);
    }

    fn tell(&self, event: Event, fields: &[Field]) {
        let trace = Trace::at_edge(self.random.as_ref());
        self.logger.log(SystemClock.now(), &trace, event, fields);
    }
}
