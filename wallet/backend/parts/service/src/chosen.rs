// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of a module: the values that the documents deliver (`registers/settings`), and
//! what the file of the program says about the institution. A value that the documents leave
//! to a country stands for the strictest one until the country has chosen.

use std::collections::BTreeMap;
use std::time::Duration;

use kit_contract::{Value, Wire as _};
use kit_ids::{BusinessZone, CalendarDate, Instant, InstitutionId};
use kit_money::Currency;
use kit_program::config::{ConfigFault, Settings};

/// The delivered values of one module.
pub(crate) struct Chosen(BTreeMap<String, Vec<String>>);

/// The parts of a delivered value: `3 per day` and `10 per hour, 50 per day` have one and two.
fn parts(value: &str) -> Vec<String> {
    let parts = value.split([',', '–']).map(str::trim);
    let parts = parts.filter(|part| !part.is_empty());
    parts
        .map(|part| part.trim_matches('`').to_owned())
        .collect()
}

fn number(text: &str) -> Option<(u32, &str)> {
    let end = text
        .find(|letter: char| !letter.is_ascii_digit())
        .unwrap_or(text.len());
    let (digits, rest) = text.split_at_checked(end)?;
    Some((digits.parse().ok()?, rest.trim()))
}

const DAY: u64 = 86_400;

fn span(text: &str) -> Option<Duration> {
    let (count, unit) = number(text)?;
    let unit = unit.split_whitespace().next()?;
    let count = u64::from(count);
    let seconds = match unit {
        "ms" => return Some(Duration::from_millis(count)),
        "s" => count,
        "min" => count.checked_mul(60)?,
        "h" => count.checked_mul(3600)?,
        "d" => count.checked_mul(DAY)?,
        _ => return None,
    };
    Some(Duration::from_secs(seconds))
}

impl Chosen {
    /// Reads the register of a module.
    pub(crate) fn delivered(register: &str) -> Result<Self, ConfigFault> {
        let invalid = ConfigFault::Invalid("settings", "the register of the module");
        let read = || {
            let register: Value = serde_json::from_str(register).ok()?;
            let mut all = BTreeMap::new();
            for row in register.get("settings")?.as_array()? {
                let keys = row.get("keys")?.as_array()?;
                let values = parts(row.get("default")?.as_str()?);
                // A row for several settings has one value for each of them, or one for all.
                for (at, key) in keys.iter().enumerate() {
                    let own = if keys.len() > 1 && values.len() == keys.len() {
                        vec![values.get(at)?.clone()]
                    } else {
                        values.clone()
                    };
                    all.insert(key.as_str()?.to_owned(), own);
                }
            }
            Some(Self(all))
        };
        read().ok_or(invalid)
    }

    fn part(&self, key: &'static str, at: usize) -> Option<&str> {
        self.0.get(key)?.get(at).map(String::as_str)
    }

    /// The span at this place of a value.
    pub(crate) fn span(&self, key: &'static str) -> Result<Duration, ConfigFault> {
        let found = self.part(key, 0).and_then(span);
        found.ok_or(ConfigFault::Invalid(key, "a span"))
    }

    /// A span that may be given in months; a month stands for its longest length.
    pub(crate) fn months(&self, key: &'static str) -> Result<Duration, ConfigFault> {
        let months = |text: &str| {
            let (count, unit) = number(text)?;
            let days = u64::from(count).checked_mul(31)?.checked_mul(DAY)?;
            unit.starts_with("month").then(|| Duration::from_secs(days))
        };
        let found = self.part(key, 0);
        let found = found.and_then(|text| months(text).or_else(|| span(text)));
        found.ok_or(ConfigFault::Invalid(key, "a span"))
    }

    /// The span in whole seconds.
    pub(crate) fn seconds(&self, key: &'static str) -> Result<u32, ConfigFault> {
        let seconds = u32::try_from(self.span(key)?.as_secs());
        seconds.map_err(|_| ConfigFault::Invalid(key, "a span"))
    }

    /// A number with at most one place after the point, in tenths.
    pub(crate) fn tenths(&self, key: &'static str) -> Result<u32, ConfigFault> {
        let read = |text: &str| {
            let (whole, part) = text.split_once('.').unwrap_or((text, "0"));
            let part: u32 = (part.len() == 1).then(|| part.parse().ok()).flatten()?;
            whole
                .parse::<u32>()
                .ok()?
                .checked_mul(10)?
                .checked_add(part)
        };
        let found = self.part(key, 0).and_then(read);
        found.ok_or(ConfigFault::Invalid(key, "a number"))
    }

    /// A length in metres.
    pub(crate) fn metres(&self, key: &'static str) -> Result<u32, ConfigFault> {
        let read = |text: &str| match number(text)? {
            (count, "m") => Some(count),
            (count, "km") => count.checked_mul(1000),
            _ => None,
        };
        let found = self.part(key, 0).and_then(read);
        found.ok_or(ConfigFault::Invalid(key, "a length"))
    }

    /// The count at this place; a unit after it is not read.
    pub(crate) fn count_at(&self, key: &'static str, at: usize) -> Result<u32, ConfigFault> {
        let found = self.part(key, at).and_then(number);
        let found = found.ok_or(ConfigFault::Invalid(key, "a number"))?;
        Ok(found.0)
    }

    pub(crate) fn count(&self, key: &'static str) -> Result<u32, ConfigFault> {
        self.count_at(key, 0)
    }

    /// All spans of a plan, as far as they are spans.
    pub(crate) fn spans(&self, key: &'static str) -> Vec<Duration> {
        let all = self.0.get(key).map_or(&[][..], Vec::as_slice);
        all.iter().filter_map(|part| span(part)).collect()
    }

    /// The minutes of the day of a list of times.
    pub(crate) fn minutes(&self, key: &'static str) -> Result<Vec<u32>, ConfigFault> {
        let all = self.0.get(key).map_or(&[][..], Vec::as_slice);
        let read = |text: &String| {
            let (hour, minute) = text.split_once(':')?;
            let (hour, minute): (u32, u32) = (hour.parse().ok()?, minute.parse().ok()?);
            (hour < 24 && minute < 60)
                .then(|| hour.checked_mul(60)?.checked_add(minute))
                .flatten()
        };
        all.iter()
            .map(read)
            .collect::<Option<_>>()
            .ok_or(ConfigFault::Invalid(key, "times of the day"))
    }

    /// The word of a choice.
    pub(crate) fn word(&self, key: &'static str) -> Result<&str, ConfigFault> {
        self.part(key, 0).ok_or(ConfigFault::Invalid(key, "a word"))
    }
}

/// The settings of [`House`], for the list of known settings.
pub(crate) const HOUSE: &[&str] = &[
    "institution",
    "currency",
    "country",
    "language",
    "timeZone",
    "weekend",
    "town",
    "webAddress",
    "pointsCurrency",
];

/// What the file of the program says about the institution. The snapshots of
/// `configuration` replace it.
#[derive(Clone)]
pub(crate) struct House {
    pub(crate) institution: InstitutionId,
    pub(crate) currency: Currency,
    pub(crate) country: String,
    pub(crate) language: String,
    pub(crate) zone: BusinessZone,
    pub(crate) zone_name: String,
    /// The days of the week without business, Monday being 1.
    weekend: Vec<i8>,
    /// The town that codes of shops show.
    pub(crate) town: String,
    /// The address of the institution in front of links.
    pub(crate) web: String,
    /// The kind of points that the institution gives.
    pub(crate) points: Currency,
}

impl House {
    pub(crate) fn read(settings: &Settings) -> Result<Self, ConfigFault> {
        let currency = Currency::parse(settings.text("currency")?);
        let points = Currency::parse_points(settings.text("pointsCurrency")?);
        let country = settings.text("country")?;
        if country.len() != 2 || !country.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(ConfigFault::Invalid("country", "two letters"));
        }
        let zone_name = settings.text("timeZone")?.to_owned();
        let zone = BusinessZone::parse(&zone_name);
        let days = settings.text("weekend")?.split(' ');
        let days = days.map(|day| day.parse().ok().filter(|day| (1..=7).contains(day)));
        let days = days.collect::<Option<_>>();
        let institution = InstitutionId::parse(settings.text("institution")?);
        Ok(Self {
            institution: institution
                .map_err(|_| ConfigFault::Invalid("institution", "an identifier"))?,
            currency: currency.map_err(|_| ConfigFault::Invalid("currency", "a currency"))?,
            country: country.to_owned(),
            language: settings.text("language")?.to_owned(),
            zone: zone.map_err(|_| ConfigFault::Invalid("timeZone", "a time zone"))?,
            zone_name,
            town: settings.text("town")?.to_owned(),
            points: points.map_err(|_| ConfigFault::Invalid("pointsCurrency", "points"))?,
            web: settings.text("webAddress")?.to_owned(),
            weekend: days.ok_or(ConfigFault::Invalid("weekend", "days from 1 to 7"))?,
        })
    }

    /// The local date and the minute of the day.
    pub(crate) fn now(&self, at: Instant) -> (CalendarDate, u16) {
        self.zone.local(at)
    }

    /// How far the local clock is ahead of the world time at the beginning of this day.
    pub(crate) fn offset_seconds(&self, at: Instant) -> Option<i64> {
        let (day, _) = self.now(at);
        let start = self.starts(day)?.unix_millis();
        let world = Instant::accept(format!("{day}T00:00:00Z").into()).ok()?;
        world.unix_millis().checked_sub(start)?.checked_div(1000)
    }

    /// The first moment of a day.
    pub(crate) fn starts(&self, day: CalendarDate) -> Option<Instant> {
        self.zone.starts(day)
    }

    /// Whether business is done on this day. Holidays are not known here, so only the days of
    /// the week count (`CFG-101`).
    pub(crate) fn business(&self, day: CalendarDate) -> bool {
        !self.weekend.contains(&day.weekday())
    }

    /// The day that lies this many business days after another one.
    pub(crate) fn later(&self, from: CalendarDate, business_days: u16) -> Option<CalendarDate> {
        let mut day = from;
        for _ in 0..business_days {
            day = day.plus_days(1)?;
            // A week without a business day has no such day.
            for _ in 0..7 {
                if !self.business(day) {
                    day = day.plus_days(1)?;
                }
            }
            if !self.business(day) {
                return None;
            }
        }
        Some(day)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: CFG-116.
    #[test]
    fn the_delivered_values_are_read_with_their_units() {
        let register = r#"{"settings": [
            {"keys": ["a.span"], "default": "180 d"},
            {"keys": ["a.limit"], "default": "10 per hour, 50 per day"},
            {"keys": ["a.first", "a.second"], "default": "3, 24 h"},
            {"keys": ["a.both", "a.too"], "default": "0"},
            {"keys": ["a.word"], "default": "`stop`"},
            {"keys": ["a.times"], "default": "06:00, 18:30"},
            {"keys": ["a.plan"], "default": "5 s, 2 min, then every 30 min"}]}"#;
        let chosen = Chosen::delivered(register).unwrap();
        assert_eq!(chosen.seconds("a.span").unwrap(), 15_552_000);
        assert_eq!(chosen.count_at("a.limit", 1).unwrap(), 50);
        assert_eq!(chosen.count("a.first").unwrap(), 3);
        assert_eq!(chosen.seconds("a.second").unwrap(), 86_400);
        assert_eq!(chosen.count("a.too").unwrap(), 0);
        assert_eq!(chosen.word("a.word").unwrap(), "stop");
        assert_eq!(chosen.minutes("a.times").unwrap(), [360, 1110]);
        assert_eq!(chosen.spans("a.plan").len(), 2);
        assert!(chosen.span("a.word").is_err());
        assert!(chosen.count("a.unknown").is_err());
    }
}
