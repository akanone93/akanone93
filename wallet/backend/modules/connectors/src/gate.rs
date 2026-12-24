// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which work a connector takes in which state: the table of §4.4 (`CNX-036`).

use crate::{ConnectorHealthState as Health, ConnectorUse as Use};

/// The kinds of work of §4.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Work {
    NewEffect,
    StoredWaiting,
    Reading,
    #[cfg_attr(not(test), expect(dead_code, reason = "used by the enquiry"))]
    Enquiry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Permission {
    Send,
    Wait,
    /// `WLT-1601`.
    Closed,
    /// A stop order.
    Stopped,
}

/// What `work` may do. `stopped` is a stop order, `blocked` an open breaker.
pub(crate) fn permitted(
    work: Work,
    (r#use, health): (Use, Health),
    stopped: bool,
    blocked: bool,
) -> Permission {
    use Permission::{Closed, Send, Stopped, Wait};
    if matches!(r#use, Use::Retired | Use::Prepared) {
        return if work == Work::StoredWaiting {
            Wait
        } else {
            Closed
        };
    }
    if stopped {
        return match work {
            Work::NewEffect | Work::Reading => Stopped,
            Work::StoredWaiting | Work::Enquiry => Wait,
        };
    }
    let open = matches!(health, Health::Healthy | Health::Degraded) && !blocked;
    match work {
        Work::NewEffect if r#use == Use::Draining => Closed,
        Work::NewEffect | Work::Reading if !open => Closed,
        Work::StoredWaiting if !open => Wait,
        _ => Send,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: CNX-036.
    #[test]
    fn each_state_permits_exactly_the_work_of_the_table() {
        use Permission::{Closed as C, Send as S, Stopped as X, Wait as W};
        let works = [
            Work::NewEffect,
            Work::StoredWaiting,
            Work::Reading,
            Work::Enquiry,
        ];
        let rows = [
            (Use::Active, Health::Healthy, false, false, [S, S, S, S]),
            (Use::Active, Health::Degraded, false, false, [S, S, S, S]),
            (Use::Active, Health::Closed, false, false, [C, W, C, S]),
            (Use::Active, Health::Paused, false, false, [C, W, C, S]),
            (Use::Active, Health::Healthy, true, false, [X, W, X, W]),
            (Use::Active, Health::Healthy, false, true, [C, W, C, S]),
            (Use::Draining, Health::Healthy, false, false, [C, S, S, S]),
            (Use::Prepared, Health::Healthy, false, false, [C, W, C, C]),
            (Use::Retired, Health::Healthy, false, false, [C, W, C, C]),
        ];
        for (r#use, health, stopped, blocked, wanted) in rows {
            let found = works.map(|w| permitted(w, (r#use, health), stopped, blocked));
            let row = (r#use, health, stopped, blocked);
            assert_eq!(found, wanted, "{row:?}");
        }
    }
}
