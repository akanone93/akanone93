// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The alarms of `risk` for staff. The module reports a state on every run of its work for as
//! long as it lasts; staff hear it at once and then once in a while, so that it covers up no
//! other alarm.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use kit_ids::Clock;
use kit_program::alerts::Alerts;

/// The time between two alarms of one kind, in milliseconds.
const AGAIN: i64 = 15 * 60 * 1_000;

pub(crate) struct Bell {
    alerts: Alerts,
    clock: Arc<dyn Clock>,
    rung: Mutex<BTreeMap<&'static str, i64>>,
}

impl Bell {
    pub(crate) fn new(alerts: Alerts, clock: Arc<dyn Clock>) -> Self {
        Self {
            alerts,
            clock,
            rung: Mutex::default(),
        }
    }

    /// Whether an alarm of this kind is due now; it then counts as rung.
    fn due(&self, about: &'static str) -> bool {
        let now = self.clock.now().unix_millis();
        let mut rung = self.rung.lock().unwrap_or_else(PoisonError::into_inner);
        let last = rung.get(about).copied();
        // A clock that was set back never silences an alarm.
        let due = last.is_none_or(|last| now < last || now.saturating_sub(last) >= AGAIN);
        if due {
            rung.insert(about, now);
        }
        due
    }

    /// Whether it rang: an alarm of this kind a short time before silences it.
    pub(crate) fn raise(&self, about: &'static str) -> bool {
        let due = self.due(about);
        if due {
            self.alerts.raise(about);
        }
        due
    }
}
