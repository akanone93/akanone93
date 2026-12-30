// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the institution and the country pack say about risk (risk.md §9).

use kit_ids::{Clock as _, SystemClock};
use kit_money::Currency;
use kit_program::config::ConfigFault;
use risk::{CaseTimes, Monitoring, RatingSettings, Settings};
use standing::{Chosen, Place};

/// How often the base amount is the limit of a release by one person.
const RELEASES: i64 = 10;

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
    let base = chosen.law_amount("devices.newDeviceMax");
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
        release_limit: base.and_then(|base| base.checked_mul(RELEASES)),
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
        monitoring: Monitoring::default(),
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
    use serde_json::json;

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
}
