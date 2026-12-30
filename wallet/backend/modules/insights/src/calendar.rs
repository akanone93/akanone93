// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Days and months of the institution.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};

use crate::{Fault, InsightModule};

pub(crate) fn date(text: &str) -> Result<Date, Fault> {
    text.parse().map_err(|_| Fault::Damaged("day"))
}

/// The same day of a month that is `months` later, or earlier with a negative number.
pub(crate) fn add_months(day: Date, months: i32) -> Result<Date, Fault> {
    let span = Span::new().try_months(months);
    let moved = span.and_then(|span| day.checked_add(span));
    moved.map_err(|_| Fault::Damaged("day"))
}

pub(crate) fn month_end(first: Date) -> Result<Date, Fault> {
    add_months(first, 1)?
        .yesterday()
        .map_err(|_| Fault::Damaged("day"))
}

impl InsightModule {
    pub(crate) fn today(&self) -> Result<Date, Fault> {
        let now: Timestamp = self
            .clock
            .now()
            .to_string()
            .parse()
            .map_err(|_| Fault::Damaged("time"))?;
        let offset = i64::from(self.settings.utc_offset_minutes).saturating_mul(60);
        let local = Span::new()
            .try_seconds(offset)
            .and_then(|offset| now.checked_add(offset))
            .map_err(|_| Fault::Damaged("time"))?;
        Ok(TimeZone::UTC.to_datetime(local).date())
    }
}
