// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of the ledger, checked against their bounds.

use kit_ids::{BusinessZone, ClosingTime};

use crate::Chart;

/// A setting outside its bounds. The settings before it stay in force.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the setting {key} is outside its bounds")]
pub struct OutOfBounds {
    /// The key of the setting.
    pub key: &'static str,
}

const HOUR: u32 = 3600;
const DAY: u32 = 86_400;

/// The settings that the ledger reads for every request. They exist only within their bounds.
#[derive(Clone, Debug)]
pub struct Settings {
    chart: Chart,
    zone: BusinessZone,
    closing: ClosingTime,
    max_lines: u16,
    hold_max_lifetime: u32,
    value_date_window: u16,
    proof_interval: u16,
}

impl Settings {
    /// The defaults of `docs/modules/ledger.md` §9 with this chart, time zone and
    /// `ledger.dayClosingTime`.
    #[must_use]
    pub const fn new(chart: Chart, zone: BusinessZone, closing: ClosingTime) -> Self {
        Self {
            chart,
            zone,
            closing,
            max_lines: 100,
            hold_max_lifetime: 30_u32.saturating_mul(DAY),
            value_date_window: 30,
            proof_interval: 300,
        }
    }

    /// The same with another `ledger.maxLines`.
    ///
    /// # Errors
    /// `OutOfBounds` outside 10 to 1,000.
    pub fn with_max_lines(mut self, lines: u16) -> Result<Self, OutOfBounds> {
        within("ledger.maxLines", (10..=1000).contains(&lines))?;
        self.max_lines = lines;
        Ok(self)
    }

    /// The same with another `ledger.holdMaxLifetime`, in seconds.
    ///
    /// # Errors
    /// `OutOfBounds` outside 1 h to 90 d.
    pub fn with_hold_max_lifetime(mut self, seconds: u32) -> Result<Self, OutOfBounds> {
        let bounds = HOUR..=90_u32.saturating_mul(DAY);
        within("ledger.holdMaxLifetime", bounds.contains(&seconds))?;
        self.hold_max_lifetime = seconds;
        Ok(self)
    }

    /// The same with another `ledger.valueDateWindow`, in days.
    ///
    /// # Errors
    /// `OutOfBounds` above 400 d.
    pub fn with_value_date_window(mut self, days: u16) -> Result<Self, OutOfBounds> {
        within("ledger.valueDateWindow", days <= 400)?;
        self.value_date_window = days;
        Ok(self)
    }

    /// The same with another `ledger.proofInterval`, in seconds.
    ///
    /// # Errors
    /// `OutOfBounds` outside 1 to 60 minutes.
    pub fn with_proof_interval(mut self, seconds: u16) -> Result<Self, OutOfBounds> {
        within(
            "ledger.proofInterval",
            (60..=HOUR).contains(&u32::from(seconds)),
        )?;
        self.proof_interval = seconds;
        Ok(self)
    }

    /// `ledger.proofInterval` in seconds.
    #[must_use]
    pub const fn proof_interval(&self) -> u16 {
        self.proof_interval
    }

    /// `ledger.chart`.
    #[must_use]
    pub const fn chart(&self) -> &Chart {
        &self.chart
    }

    /// The time zone of the institution.
    #[must_use]
    pub const fn zone(&self) -> &BusinessZone {
        &self.zone
    }

    /// `ledger.dayClosingTime`.
    #[must_use]
    pub const fn closing(&self) -> ClosingTime {
        self.closing
    }

    /// `ledger.maxLines`.
    #[must_use]
    pub const fn max_lines(&self) -> u16 {
        self.max_lines
    }

    /// `ledger.holdMaxLifetime` in seconds.
    #[must_use]
    pub const fn hold_max_lifetime(&self) -> u32 {
        self.hold_max_lifetime
    }

    /// `ledger.valueDateWindow` in days.
    #[must_use]
    pub const fn value_date_window(&self) -> u16 {
        self.value_date_window
    }
}

const fn within(key: &'static str, fits: bool) -> Result<(), OutOfBounds> {
    if fits {
        Ok(())
    } else {
        Err(OutOfBounds { key })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests may stop")]

    use super::*;

    fn settings() -> Settings {
        let zone = BusinessZone::parse("Africa/Addis_Ababa").unwrap();
        Settings::new(
            Chart::standard(),
            zone,
            ClosingTime::parse("00:00").unwrap(),
        )
    }

    // Verifies: LED-012, LED-018, LED-036.
    #[test]
    fn settings_have_the_defaults_and_bounds_of_the_document() {
        let defaults = settings();
        assert_eq!(defaults.max_lines(), 100);
        assert_eq!(defaults.hold_max_lifetime(), 30 * 24 * 3600);
        assert_eq!(defaults.value_date_window(), 30);
        for (lines, fits) in [(9, false), (10, true), (1000, true), (1001, false)] {
            assert_eq!(settings().with_max_lines(lines).is_ok(), fits, "{lines}");
        }
        let longest = 90 * 24 * 3600;
        for (seconds, fits) in [
            (3599, false),
            (3600, true),
            (longest, true),
            (longest + 1, false),
        ] {
            let changed = settings().with_hold_max_lifetime(seconds);
            assert_eq!(changed.is_ok(), fits, "{seconds}");
        }
        for (days, fits) in [(0, true), (400, true), (401, false)] {
            assert_eq!(
                settings().with_value_date_window(days).is_ok(),
                fits,
                "{days}"
            );
        }
    }
}
