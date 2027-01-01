// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the institution and the country pack say about connectors (connectors.md §9).

use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::Duration;

use connectors::Settings;
use kit_program::config::ConfigFault;
use standing::Chosen;

const MINUTE: u64 = 60;
const HOUR: u64 = 3_600;
const DAY: u64 = 86_400;

/// The values in force.
pub(crate) struct Told {
    pub(crate) settings: Arc<Settings>,
    /// The time between two health checks.
    pub(crate) check: Duration,
}

/// A number of another type within its bounds.
fn within<T: TryFrom<u64>>(
    key: &'static str,
    found: u64,
    bounds: RangeInclusive<u64>,
) -> Result<T, ConfigFault> {
    let found = Some(found).filter(|found| bounds.contains(found));
    let found = found.and_then(|found| T::try_from(found).ok());
    found.ok_or(ConfigFault::Invalid(key, "a value within its bounds"))
}

/// A time within its bounds, which are seconds.
fn timed(
    key: &'static str,
    found: Duration,
    bounds: RangeInclusive<u64>,
) -> Result<Duration, ConfigFault> {
    let low = Duration::from_secs(*bounds.start());
    let high = Duration::from_secs(*bounds.end());
    let found = Some(found).filter(|found| (low..=high).contains(found));
    found.ok_or(ConfigFault::Invalid(key, "a time within its bounds"))
}

/// The plan of enquiries: one that begins late or stops for more than a day would leave the
/// outcome of a payment unknown.
fn enquiries(chosen: &Chosen) -> Result<Vec<Duration>, ConfigFault> {
    let key = "connector.enquirySchedule";
    let wrong = || ConfigFault::Invalid(key, "rising times, the last one `then every …`");
    let mut plan = Vec::new();
    for at in 0..20 {
        let Some(text) = chosen.text_at(key, at) else {
            break;
        };
        let last = chosen.text_at(key, at.saturating_add(1)).is_none();
        if text.starts_with("then every ") != last {
            return Err(wrong());
        }
        let text = text.trim_start_matches("then every ");
        plan.push(standing::span(text).ok_or_else(wrong)?);
    }
    let rising = plan.windows(2).all(|two| two.first() < two.last());
    let first = plan
        .first()
        .is_some_and(|first| !first.is_zero() && first.as_secs() <= MINUTE);
    let daily = plan.last().is_some_and(|last| last.as_secs() <= DAY);
    (rising && first && daily).then_some(plan).ok_or_else(wrong)
}

/// The days before its end at which a credential is told.
fn warnings(chosen: &Chosen) -> Result<Vec<u32>, ConfigFault> {
    let key = "connector.credentialWarning";
    let days = chosen.numbers(key)?;
    let falling = days.windows(2).all(|two| two.first() > two.last());
    let fine = falling && (3..=10).contains(&days.len()) && days.last().is_some_and(|day| *day > 0);
    fine.then_some(days)
        .ok_or(ConfigFault::Invalid(key, "3 to 10 falling numbers of days"))
}

/// Reads the values in force.
///
/// # Errors
/// Names the key of a value that cannot be used.
pub(crate) fn told(chosen: &Chosen) -> Result<Told, ConfigFault> {
    let breaker = "connector.breaker";
    let limits = chosen.shaped(
        breaker,
        "{}% of at least {} calls in {}, or {} failures in a row; pause {}, doubling to {}; \
        {} good probes",
    )?;
    let retry = "connector.retry";
    let delays = chosen.shaped(retry, "After {}, then twice as long each time up to {}")?;
    let count = |at| limits.count(at).map(u64::from);
    let time = |key, bounds| timed(key, chosen.span(key)?, bounds);
    let refusals = "connector.refusalLimit";
    let (callback, file) = ("connector.callbackMaxSize", "connector.fileMaxSize");
    let settings = Settings {
        breaker_percent: within(breaker, count(0)?, 5..=100)?,
        breaker_calls: within(breaker, count(1)?, 5..=1_000)?,
        breaker_window: timed(breaker, limits.span(2)?, 10..=10 * MINUTE)?,
        breaker_row: within(breaker, count(3)?, 2..=50)?,
        breaker_pause: timed(breaker, limits.span(4)?, 1..=HOUR)?,
        breaker_longest: timed(breaker, limits.span(5)?, 1..=HOUR)?,
        breaker_probes: within(breaker, count(6)?, 1..=50)?,
        retry_first: delays.span(0)?,
        retry_longest: timed(retry, delays.span(1)?, 1..=6 * HOUR)?,
        enquiry_schedule: enquiries(chosen)?,
        callback_bytes: within(callback, chosen.bytes(callback)?, 16 << 10..=10 << 20)?,
        refusal_limit: within(refusals, chosen.count(refusals)?.into(), 5..=1_000)?,
        match_wait: time("connector.matchWait", 10..=DAY)?,
        file_bytes: within(file, chosen.bytes(file)?, 1 << 20..=2 << 30)?,
        file_late: time("connector.fileLateAfter", 5 * MINUTE..=DAY)?,
        drain_minimum: time("connector.drainMinimum", DAY..=120 * DAY)?,
        credential_warning: warnings(chosen)?,
        unknown_alert_age: time("connector.unknownAlertAge", MINUTE..=7 * DAY)?,
        report_max_age: time("connector.reportMaxAge", 30 * DAY..=365 * DAY)?,
        model_review_months: chosen.law_number("aml.modelReviewMonths"),
        ..Settings::default()
    };
    let first =
        (Duration::from_millis(100)..=Duration::from_secs(MINUTE)).contains(&settings.retry_first);
    if !first || settings.retry_first > settings.retry_longest {
        return Err(ConfigFault::Invalid(
            retry,
            "a first delay within its bounds",
        ));
    }
    if settings.breaker_pause > settings.breaker_longest {
        return Err(ConfigFault::Invalid(breaker, "a longest pause"));
    }
    Ok(Told {
        settings: Arc::new(settings),
        check: time("connector.healthInterval", 5..=5 * MINUTE)?,
    })
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "a test fails loudly"
    )]

    use serde_json::json;

    use super::*;

    const REGISTER: &str = include_str!("../../../../registers/settings/connectors.json");

    fn read(key: &str, value: &str) -> Result<Told, ConfigFault> {
        let mut all: serde_json::Value = serde_json::from_str(REGISTER).unwrap();
        for row in all["settings"].as_array_mut().unwrap() {
            if row["keys"] == json!([key]) {
                row["default"] = value.into();
            }
        }
        told(&Chosen::delivered(&all.to_string()).unwrap())
    }

    // Verifies: CFG-113, CNX-015, CNX-018, CNX-033, CNX-041, CNX-072.
    #[test]
    fn every_setting_of_connectors_reaches_the_module() {
        let usual = told(&Chosen::delivered(REGISTER).unwrap()).unwrap();
        // The module has the same values of its own, but for the size of a file, which the
        // register sets higher.
        let same = Settings {
            file_bytes: 200 << 20,
            ..Settings::default()
        };
        assert_eq!(*usual.settings, same);
        assert_eq!(usual.check, Duration::from_secs(15));
        let breaker = "20% of at least 9 calls in 60 s, or 3 failures in a row; pause 2 s, \
            doubling to 10 min; 2 good probes";
        let changed = [
            ("connector.breaker", breaker),
            (
                "connector.retry",
                "After 200 ms, then twice as long each time up to 1 min",
            ),
            ("connector.enquirySchedule", "5 s, 1 min, then every 1 h"),
            ("connector.unknownAlertAge", "10 min"),
            ("connector.callbackMaxSize", "16 KiB"),
            ("connector.refusalLimit", "7 refusals per minute"),
            ("connector.matchWait", "30 s"),
            ("connector.fileLateAfter", "5 min"),
            ("connector.fileMaxSize", "1 MiB"),
            (
                "connector.credentialWarning",
                "30, 10 and 2 d before the end",
            ),
            ("connector.reportMaxAge", "30 d"),
            ("connector.drainMinimum", "1 d"),
        ];
        for (key, value) in changed {
            let found = read(key, value).map(|found| found.settings);
            assert!(found.is_ok_and(|found| found != usual.settings), "{key}");
        }
        let found = read("connector.healthInterval", "5 s").unwrap();
        assert_eq!(found.check, Duration::from_secs(5));
    }

    // Verifies: CFG-111, CNX-018, CNX-033.
    #[test]
    fn a_value_outside_its_bounds_is_refused() {
        let wrong = [
            ("connector.breaker", "never"),
            (
                "connector.breaker",
                "4% of at least 20 calls in 30 s, or 5 failures in a row; pause 15 s, doubling \
                to 5 min; 5 good probes",
            ),
            (
                "connector.breaker",
                "50% of at least 20 calls in 30 s, or 5 failures in a row; pause 10 min, \
                doubling to 5 min; 5 good probes",
            ),
            (
                "connector.retry",
                "After 50 ms, then twice as long each time up to 30 s",
            ),
            ("connector.enquirySchedule", "2 min, then every 30 min"),
            ("connector.enquirySchedule", "10 s, 30 s"),
            ("connector.enquirySchedule", "10 s, then every 2 d"),
            ("connector.enquirySchedule", "30 s, 10 s, then every 30 min"),
            ("connector.credentialWarning", "7 and 1 d before the end"),
            (
                "connector.credentialWarning",
                "1, 7 and 30 d before the end",
            ),
            ("connector.refusalLimit", "4"),
            ("connector.healthInterval", "1 s"),
            ("connector.callbackMaxSize", "11 MiB"),
            ("connector.reportMaxAge", "400 d"),
        ];
        for (key, value) in wrong {
            assert!(read(key, value).is_err(), "{key}: {value}");
        }
    }
}
