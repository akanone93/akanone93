// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The business day: opening the next one, closing the old one.

use kit_db::Tx;
use kit_ids::BusinessDate;

use crate::queries::{Now, TurnDay};
use crate::source::Source;
use crate::values::{date, instant};
use crate::{Fault, Ledger, LedgerDayOpened, LedgerEvent};

impl Ledger {
    /// The business day that should be open at this moment, by the clock of the database, the
    /// time zone and `ledger.dayClosingTime`.
    ///
    /// # Errors
    /// Every `DbError` as `Database`.
    pub async fn due_day<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
    ) -> Result<BusinessDate, Fault> {
        let (now,) = source
            .into()
            .optional::<Now>(())
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        let settings = self.settings();
        settings
            .zone()
            .business_date(instant(now)?, settings.closing())
            .map_err(|_| Fault::Damaged("time of the database"))
    }

    /// Opens the next business day if `due` is later than the open one; the open one becomes
    /// `closing`. Opens one day only, so that no day is left out: call it again, each time in a
    /// transaction of its own, until it answers nothing. Nobody who posts waits for it.
    ///
    /// # Errors
    /// Every `DbError` as `Database`.
    pub async fn turn_day(
        &self,
        tx: &mut Tx<'_>,
        due: BusinessDate,
    ) -> Result<Option<BusinessDate>, Fault> {
        let (opened,) = tx
            .optional::<TurnDay>((&due.to_string(),))
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        let Some(opened) = opened.as_deref().map(date).transpose()? else {
            return Ok(None);
        };
        let event = LedgerDayOpened {
            business_date: opened,
            totals: Vec::new(),
        };
        self.tell(tx, LedgerEvent::DayOpened(event)).await?;
        Ok(Some(opened))
    }
}
