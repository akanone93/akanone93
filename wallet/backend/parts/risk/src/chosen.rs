// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the institution and the country pack say about risk (risk.md §9).

use kit_ids::{Clock as _, SystemClock};
use kit_money::Currency;
use kit_program::config::ConfigFault;
use risk::{CaseTimes, Catalog, Monitoring, Packs, RatingSettings, RuleLimits, Settings};
use standing::{Chosen, Place};

/// A span in milliseconds.
fn millis(chosen: &Chosen, key: &'static str) -> Result<u64, ConfigFault> {
    let found = u64::try_from(chosen.span(key)?.as_millis());
    found.map_err(|_| ConfigFault::Invalid(key, "a span"))
}

/// A count as the type of a field.
fn small<T: TryFrom<u32>>(chosen: &Chosen, key: &'static str) -> Result<T, ConfigFault> {
    let found = T::try_from(chosen.count(key)?);
    found.map_err(|_| ConfigFault::Invalid(key, "a smaller number"))
}

/// The number of days that stands in a value after this word, in seconds.
fn named(chosen: &Chosen, key: &'static str, name: &str) -> Result<u32, ConfigFault> {
    let days = (0..8).find_map(|at| {
        let (word, rest) = chosen.text_at(key, at)?.split_once(' ')?;
        let days = rest.strip_suffix(" d")?.replace(',', "").parse::<u32>();
        (word == name).then_some(days.ok()?)
    });
    let seconds = days.and_then(|days| days.checked_mul(86_400));
    seconds.ok_or(ConfigFault::Invalid(key, "days for each name"))
}

/// The hours of a report to an authority, in seconds. An institution can only be quicker.
fn report(chosen: &Chosen) -> Option<u32> {
    let law = chosen.law_number("aml.strHours")?.checked_mul(3_600)?;
    let own = chosen.seconds("risk.reportDeadline").unwrap_or(law);
    Some(law.min(own))
}

/// How long after the hour and after midnight the runs of monitoring start, in seconds.
fn monitoring(chosen: &Chosen) -> Result<Monitoring, ConfigFault> {
    let key = "risk.monitoringTimes";
    let after = |at, word| chosen.text_at(key, at)?.strip_prefix(word);
    let hourly = after(0, "hourly at minute ").and_then(|text| text.parse::<u32>().ok());
    let hourly = hourly.filter(|minute| *minute < 60);
    let daily = after(1, "daily at ").and_then(|text| {
        let (hour, minute) = text.split_once(':')?;
        let (hour, minute) = (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?);
        let minutes = hour.checked_mul(60)?.checked_add(minute)?;
        (hour < 24 && minute < 60).then_some(minutes)
    });
    let found = hourly.zip(daily).and_then(|(hourly, daily)| {
        Some(Monitoring {
            hourly_delay: hourly.checked_mul(60)?,
            daily_delay: daily.checked_mul(60)?,
        })
    });
    found.ok_or(ConfigFault::Invalid(key, "a minute and a time"))
}

/// What one person may release alone: so many times the base amount, or an amount. Nothing
/// where it cannot be read; then nobody releases alone.
fn release_limit(chosen: &Chosen, base: Option<i64>) -> Option<i64> {
    let key = "risk.releaseLimit";
    let said = chosen.text_at(key, 0)?;
    match said.strip_suffix(" times `risk.baseAmount") {
        Some(times) => base?.checked_mul(times.parse().ok()?),
        None => chosen.minor_at(key, 0, 0),
    }
}

/// The amount that the thresholds of money are measured by. An institution may name its own, at
/// most ten times that of the country.
fn base_amount(own: Option<i64>, law: Option<i64>) -> Result<Option<i64>, ConfigFault> {
    let most = law.map_or(i64::MAX, |law| law.saturating_mul(10));
    if own.is_some_and(|own| own <= 0 || own > most) {
        return Err(ConfigFault::Invalid("risk.baseAmount", "within its bounds"));
    }
    Ok(own.or(law))
}

fn base(chosen: &Chosen) -> Result<Option<i64>, ConfigFault> {
    let own = chosen.minor_at("risk.baseAmount", 0, 0);
    base_amount(own, chosen.law_amount("devices.newDeviceMax"))
}

/// What a set of rules may name. Without a base amount no threshold has a value, and a set that
/// names one is refused.
pub(crate) fn catalog(chosen: &Chosen, country: &str) -> Result<Catalog, ConfigFault> {
    let limits = RuleLimits {
        bytes: small(chosen, "risk.ruleSetMaxBytes")?,
        rules: small(chosen, "risk.ruleMaxCount")?,
        conditions: small(chosen, "risk.ruleMaxConditions")?,
        list: small(chosen, "risk.ruleListMax")?,
    };
    let known = match base(chosen)?.filter(|base| *base > 0) {
        None => Catalog::default(),
        Some(base) => {
            let packs = Packs::new(base, country);
            let invalid = ConfigFault::Invalid("risk.baseAmount", "an amount for every threshold");
            packs.catalog().map_err(|_| invalid)?
        }
    };
    Ok(Catalog { limits, ..known })
}

/// The hours for an alert of high, medium and low severity, in seconds. A law that is there and
/// cannot be read gives no time at all: the alert is due at once.
fn alerts(chosen: &Chosen) -> Option<[u32; 3]> {
    Some(hours(&chosen.law_table("aml.alertHours")?))
}

fn hours(law: &serde_json::Value) -> [u32; 3] {
    ["high", "medium", "low"].map(|name| {
        let hours = law.get(name).and_then(serde_json::Value::as_u64);
        let hours = hours.and_then(|hours| u32::try_from(hours).ok());
        hours.and_then(|h| h.checked_mul(3_600)).unwrap_or(0)
    })
}

pub(crate) fn settings(
    chosen: &Chosen,
    place: &Place,
    currency: Currency,
) -> Result<Settings, ConfigFault> {
    let offset = place.offset_seconds(SystemClock.now()).unwrap_or(0);
    let life = |name| named(chosen, "risk.listEntryLife", name).map(u64::from);
    let review = |name| {
        let seconds = named(chosen, "risk.ratingReview", name)?;
        Ok::<_, ConfigFault>(seconds.div_euclid(86_400))
    };
    let base = base(chosen)?;
    Ok(Settings {
        zone_offset_seconds: i32::try_from(offset).unwrap_or(0),
        decision_deadline_ms: millis(chosen, "risk.decisionDeadline")?,
        score_timeout_ms: millis(chosen, "risk.scoreTimeout")?,
        signal_max_lag_seconds: chosen.span("risk.signalMaxLag")?.as_secs(),
        distinct_max: small(chosen, "risk.distinctMax")?,
        block_confirm_seconds: chosen.seconds("risk.blockConfirmTime")?,
        list_life_seconds: [life("block")?, life("allow")?, life("watch")?],
        sim_max_age_seconds: chosen.span("risk.simStatusMaxAge")?.as_secs(),
        signal_sample: small(chosen, "risk.signalSample")?,
        upkeep_batch: small(chosen, "risk.upkeepBatch")?,
        rule_review_seconds: chosen.seconds("risk.ruleReviewAge")?,
        silent_period_seconds: chosen.seconds("risk.silentPeriod")?,
        urgent_life_seconds: chosen.seconds("risk.urgentRuleLife")?,
        surge_factor_tenths: u16::try_from(chosen.tenths("risk.surgeFactor")?)
            .map_err(|_| ConfigFault::Invalid("risk.surgeFactor", "a factor"))?,
        screening_deadline_ms: millis(chosen, "risk.screeningDeadline")?,
        hold_weak: chosen.word("risk.screeningHoldFrom")? == "weak",
        name_similarity_percent: small(chosen, "risk.nameSimilarity")?,
        list_max_age_seconds: chosen.seconds("risk.screeningListMaxAge")?,
        clearance_life_seconds: chosen.seconds("risk.clearanceLife")?,
        release_limit: release_limit(chosen, base),
        cases: CaseTimes {
            review: chosen.seconds("risk.reviewDeadline")?,
            claim_timeout: chosen.seconds("risk.claimTimeout")?,
            information: chosen.seconds("risk.informationTime")?,
            report: report(chosen),
            file_max: u64::from(chosen.count("risk.fileMax")?).saturating_mul(1 << 20),
            alert: alerts(chosen),
            ..CaseTimes::default()
        },
        rating: RatingSettings {
            review_days: [review("low")?, review("medium")?, review("high")?],
            ..RatingSettings::default()
        },
        monitoring: monitoring(chosen)?,
        fraud_report_hours: chosen.law_number("incidents.fraudReportHours"),
        recheck_share_ppm: chosen
            .tenths("risk.recheckShare")?
            .checked_mul(1_000)
            .ok_or(ConfigFault::Invalid("risk.recheckShare", "percent"))?,
        ..Settings::new(currency.code(), &place.country)
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test")]

    use serde_json::json;

    // Verifies: CFG-113.
    #[test]
    fn the_runs_and_the_release_of_one_person_are_read_from_the_settings() {
        let register = include_str!("../../../../registers/settings/risk.json");
        let chosen = standing::Chosen::delivered(register).unwrap();
        // `risk.monitoringTimes`: minute 10, and two o'clock.
        let runs = super::monitoring(&chosen).unwrap();
        assert_eq!((runs.hourly_delay, runs.daily_delay), (600, 7_200));
        // `risk.releaseLimit`: ten times the base amount; without a base nobody releases alone.
        assert_eq!(super::release_limit(&chosen, Some(5_000)), Some(50_000));
        assert_eq!(super::release_limit(&chosen, None), None);
        assert_eq!(super::release_limit(&chosen, Some(i64::MAX)), None);
        let own = |key: &str, text: &str| {
            let one = json!({"settings": [{"keys": [key], "default": text}]});
            standing::Chosen::delivered(&one.to_string()).unwrap()
        };
        let amount = own("risk.releaseLimit", "70000");
        assert_eq!(super::release_limit(&amount, Some(5_000)), Some(70_000));
        for wrong in [
            "hourly at minute 60, daily at 02:00",
            "daily at 02:00",
            "hourly at minute 5, daily at 24:00",
        ] {
            let chosen = own("risk.monitoringTimes", wrong);
            assert!(super::monitoring(&chosen).is_err(), "{wrong}");
        }
    }

    // Verifies: CFG-113.
    #[test]
    fn hours_that_cannot_be_read_make_an_alert_due_at_once() {
        let key = "aml.alertHours";
        let read = |law| super::hours(&law);
        let whole = json!({"high": 24, "medium": 72, "low": 168});
        assert_eq!(read(whole), [86_400, 259_200, 604_800], "{key}");
        assert_eq!(read(json!({"high": "24", "low": -1})), [0, 0, 0], "{key}");
        assert_eq!(read(json!({"high": 4_000_000_000_u64})), [0, 0, 0], "{key}");
    }

    #[test]
    fn a_set_of_rules_may_name_the_thresholds_only_with_a_base_amount() {
        let of = |base: &str| {
            let rows = [
                ("risk.baseAmount", base),
                ("risk.ruleSetMaxBytes", "262,144"),
                ("risk.ruleMaxCount", "500"),
                ("risk.ruleMaxConditions", "64"),
                ("risk.ruleListMax", "7"),
            ];
            let rows = rows.map(|(key, text)| json!({"keys": [key], "default": text}));
            standing::Chosen::delivered(&json!({"settings": rows}).to_string()).unwrap()
        };
        let known = super::catalog(&of("50000"), "XT").unwrap();
        assert_eq!(known.thresholds.get("homeCountries"), Some(&json!(["XT"])));
        assert_eq!((known.limits.bytes, known.limits.list), (262_144, 7));
        assert_ne!(known.warnings, [""; 0]);
        let classes = known.thresholds.get("takeover.simClass");
        assert_eq!(classes, Some(&json!(["under_24h", "under_3d"])));
        // The words of the register are no amount, and the country says nothing here.
        let without = super::catalog(&of("`devices.newDeviceMax` of the country pack"), "XT");
        let without = without.unwrap();
        assert!(without.thresholds.is_empty());
        assert_eq!(without.limits.list, 7);
        assert!(super::catalog(&of("0"), "XT").is_err());
        assert_eq!(
            super::base_amount(Some(1_000), Some(100)).unwrap(),
            Some(1_000)
        );
        assert!(super::base_amount(Some(1_001), Some(100)).is_err());
        assert_eq!(super::base_amount(None, Some(100)).unwrap(), Some(100));
    }
}
