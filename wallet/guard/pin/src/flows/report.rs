// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The word of this service to the guard: a new PIN was set. It is stored with the PIN and sent
//! again until the guard has confirmed it.

use std::time::Duration;

use tokio::time::timeout;

use super::number::later;
use crate::service::PinService;
use crate::store::report::{self, Due};
use crate::{Guard, KeyService, PinError, Source};

/// How long the guard has for an answer.
const PATIENCE: Duration = Duration::from_secs(2);
/// The first pause after a report without an answer, in milliseconds. It doubles.
const FIRST_PAUSE: u64 = 1000;
/// The longest pause.
const LONGEST_PAUSE: u64 = 60_000;
/// Reports of one round.
const ROUND: u32 = 100;

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Sends every report whose time has come, and returns how many the guard has confirmed.
    /// The program calls it again and again, on every instance.
    ///
    /// # Errors
    /// [`PinError::NotAvailable`]; what was not noted as confirmed is sent again.
    pub async fn send_reports(&self) -> Result<u32, PinError> {
        let now = self.source.now()?;
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        let due = report::due(&tx, now, ROUND).await?;
        tx.commit().await?;
        drop(client);
        let mut confirmed = 0_u32;
        for due in due {
            if self.send(&due).await? {
                confirmed = confirmed.saturating_add(1);
            }
        }
        Ok(confirmed)
    }

    /// Tries once, right after a PIN was set. A failure changes nothing: the report stays due.
    pub(super) async fn tell_guard_now(&self) {
        let sent = timeout(PATIENCE, self.send_reports()).await;
        drop(sent);
    }

    async fn send(&self, due: &Due) -> Result<bool, PinError> {
        let answer = timeout(PATIENCE, self.guard.report_pin_set(&due.report)).await;
        let is_confirmed = matches!(answer, Ok(Ok(())));
        let now = self.source.now()?;
        let doubled = 1_u64.checked_shl(due.sent.min(16)).unwrap_or(1);
        let pause = FIRST_PAUSE.saturating_mul(doubled).min(LONGEST_PAUSE);
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        report::sent(&tx, due, is_confirmed.then_some(now), later(now, pause)?).await?;
        tx.commit().await?;
        Ok(is_confirmed)
    }
}
