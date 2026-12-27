// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! When a movement is executed (MOV-006) and how long a submission is waited for
//! (MOV-018).

use std::time::Duration;

use kit_ids::BusinessDate;
use kit_money::Currency;

use crate::MovementError;
use crate::engine::{Engine, Fault};

/// The answer of the calendar: cut-off times and holidays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionDay {
    /// It is executed today.
    Today,
    /// It cannot be executed today; it is executed on this date.
    On(BusinessDate),
}

impl Engine {
    /// The later date of execution, if it is not today. Without an answer, or with a date
    /// that has passed, the quote is refused: nothing is guessed.
    pub(crate) fn executes_on(
        &self,
        movement_type: &str,
        currency: Currency,
    ) -> Result<Option<BusinessDate>, Fault> {
        let now = self.parts.clock.now();
        let answer = self
            .parts
            .configuration
            .execution_day(movement_type, currency, now);
        match answer {
            Some(ExecutionDay::Today) => Ok(None),
            Some(ExecutionDay::On(date))
                if now.to_string().get(..10) <= Some(date.to_string().as_str()) =>
            {
                Ok(Some(date))
            }
            _ => Err(MovementError::NetworkUnavailable.into()),
        }
    }

    /// `movement.submitWait`, kept within its bounds of 1 to 20 seconds.
    pub(crate) fn submit_wait(&self) -> Duration {
        let set = self.parts.configuration.submit_wait_ms();
        Duration::from_millis(set.clamp(1_000, 20_000))
    }
}
