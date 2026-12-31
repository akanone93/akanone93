// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The country and the days of the institution, as its pack states them.

use std::collections::BTreeSet;

use configuration::calendar::Rest;
use configuration::values::Setting;
use kit_ids::{BusinessZone, CalendarDate, Instant};
use kit_money::Currency;
use kit_program::config::{ConfigFault, Settings};

use crate::source::Release;

/// The settings of [`Own`], for the list of known settings.
pub const OWN: &[&str] = &["currency", "town", "webAddress", "pointsCurrency"];

/// What no document says yet, from the file of the program.
#[derive(Clone)]
pub struct Own {
    currency: Currency,
    town: String,
    web: String,
    points: Currency,
}

impl Own {
    /// Reads the file of the program.
    ///
    /// # Errors
    /// Names the setting that is missing or wrong.
    pub fn read(settings: &Settings) -> Result<Self, ConfigFault> {
        let currency = Currency::parse(settings.text("currency")?);
        let points = Currency::parse_points(settings.text("pointsCurrency")?);
        Ok(Self {
            currency: currency.map_err(|_| ConfigFault::Invalid("currency", "a currency"))?,
            town: settings.text("town")?.to_owned(),
            web: settings.text("webAddress")?.to_owned(),
            points: points.map_err(|_| ConfigFault::Invalid("pointsCurrency", "points"))?,
        })
    }
}

/// Where the institution is, as the pack states it.
#[derive(Clone)]
pub struct Place {
    /// The country, in two letters.
    pub country: String,
    /// The language in which it speaks where a person has chosen none.
    pub language: String,
    /// The time zone.
    pub zone: BusinessZone,
    /// Its name or rule.
    pub zone_name: String,
    /// The days without business, of the country and of the institution.
    rest: Rest,
}

/// What is known of the institution.
#[derive(Clone)]
pub struct House {
    /// The main currency, which the pack allows.
    pub currency: Currency,
    place: Place,
    /// The town that codes of shops show.
    pub town: String,
    /// The address of the institution in front of links.
    pub web: String,
    /// The kind of points that the institution gives.
    pub points: Currency,
}

fn words(release: &Release, key: &str) -> BTreeSet<String> {
    match release.law(key) {
        Some(Setting::List(all)) => all,
        Some(Setting::Code(word)) => BTreeSet::from([word]),
        _ => BTreeSet::new(),
    }
}

/// The most days in a row on which nothing is done.
const LONGEST_REST: u8 = 31;

impl core::ops::Deref for House {
    type Target = Place;

    fn deref(&self) -> &Place {
        &self.place
    }
}

/// The currency, if the pack allows it.
fn allowed(currency: Currency, release: &Release) -> Result<Currency, ConfigFault> {
    let known = words(release, "money.currencies").contains(currency.code());
    known
        .then_some(currency)
        .ok_or(ConfigFault::Invalid("currency", "a currency of the pack"))
}

impl House {
    /// The institution of this release.
    ///
    /// # Errors
    /// Names the key of the pack that says nothing that can be used.
    pub fn of(own: &Own, release: &Release) -> Result<Self, ConfigFault> {
        Ok(Self {
            currency: allowed(own.currency, release)?,
            place: Place::of(release)?,
            town: own.town.clone(),
            web: own.web.clone(),
            points: own.points,
        })
    }
}

impl Place {
    /// The place of this release.
    ///
    /// # Errors
    /// Names the key of the pack that says nothing that can be used.
    pub fn of(release: &Release) -> Result<Self, ConfigFault> {
        let first = |key: &'static str| {
            let found = words(release, key).into_iter().next();
            found.ok_or(ConfigFault::Invalid(key, "a value of the pack"))
        };
        let zone_name = first("calendar.timeZone")?;
        let zone = BusinessZone::of_pack(&zone_name);
        Ok(Self {
            country: release.country().to_owned(),
            language: first("languages.default")?,
            zone: zone.map_err(|_| ConfigFault::Invalid("calendar.timeZone", "a time zone"))?,
            zone_name,
            rest: (release.rest()).ok_or(ConfigFault::Invalid("calendar", "days that exist"))?,
        })
    }

    /// The moment at which this many business days after a moment have ended.
    #[must_use]
    pub fn ends(&self, from: Instant, business_days: u16) -> Option<Instant> {
        let last = self.later(self.now(from).0, business_days)?;
        self.starts(last.plus_days(1)?)
    }

    /// The local date and the minute of the day.
    #[must_use]
    pub fn now(&self, at: Instant) -> (CalendarDate, u16) {
        self.zone.local(at)
    }

    /// How far the local clock is ahead of the world time at the beginning of this day.
    ///
    /// # Errors
    /// If it cannot be told: nobody may take the world time instead.
    pub fn offset_seconds(&self, at: Instant) -> Result<i64, ConfigFault> {
        let (day, _) = self.now(at);
        let ahead = || {
            let start = self.starts(day)?.unix_millis();
            let world = Instant::parse(&format!("{day}T00:00:00.000Z")).ok()?;
            world.unix_millis().checked_sub(start)?.checked_div(1000)
        };
        ahead().ok_or(ConfigFault::Invalid("calendar.timeZone", "a time zone"))
    }

    /// The first moment of a day.
    #[must_use]
    pub fn starts(&self, day: CalendarDate) -> Option<Instant> {
        self.zone.starts(day)
    }

    /// The holidays of the country and of the institution, as `YYYY-MM-DD`.
    pub fn holidays(&self) -> impl Iterator<Item = &str> {
        self.rest.holidays.iter().map(String::as_str)
    }

    /// Whether this day of the week is without business, Monday being 1.
    #[must_use]
    pub fn rests(&self, weekday: i8) -> bool {
        self.rest.weekend.contains(&weekday)
    }

    /// Whether business is done on this day (`CFG-100`).
    #[must_use]
    pub fn business(&self, day: CalendarDate) -> bool {
        !self.rests(day.weekday()) && !self.rest.holidays.contains(&day.to_string())
    }

    /// The day that lies this many business days after another one.
    #[must_use]
    pub fn later(&self, from: CalendarDate, business_days: u16) -> Option<CalendarDate> {
        self.walk(from, business_days, 1)
    }

    /// The day that lies this many business days before another one.
    #[must_use]
    pub fn earlier(&self, from: CalendarDate, business_days: u16) -> Option<CalendarDate> {
        self.walk(from, business_days, -1)
    }

    fn walk(&self, from: CalendarDate, business_days: u16, step: i32) -> Option<CalendarDate> {
        let mut day = from;
        for _ in 0..business_days {
            day = day.plus_days(step)?;
            // So many days without business in a row are a mistake, not a calendar.
            for _ in 0..LONGEST_REST {
                if !self.business(day) {
                    day = day.plus_days(step)?;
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
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    // Verifies: CFG-003 (U).
    #[test]
    fn the_clock_of_the_institution_is_ahead_by_its_zone() {
        let ahead = |zone: &str, at: &str| {
            let place = Place {
                country: "XX".to_owned(),
                language: "en".to_owned(),
                zone: BusinessZone::parse(zone).unwrap(),
                zone_name: zone.to_owned(),
                rest: Rest::default(),
            };
            place.offset_seconds(Instant::parse(at).unwrap()).unwrap()
        };
        for (zone, at, seconds) in [
            ("Africa/Addis_Ababa", "2026-03-10T09:00:00.000Z", 10_800),
            ("Africa/Addis_Ababa", "2026-03-10T22:30:00.000Z", 10_800),
            ("America/New_York", "2026-01-10T03:00:00.000Z", -18_000),
            ("America/New_York", "2026-07-10T12:00:00.000Z", -14_400),
            ("Asia/Kathmandu", "2026-03-10T09:00:00.000Z", 20_700),
        ] {
            assert_eq!(ahead(zone, at), seconds, "{zone} {at}");
        }
    }

    // Verifies: CFG-100 (U).
    #[test]
    fn business_days_are_counted_in_both_directions() {
        let date = |text: &str| CalendarDate::parse(text).unwrap();
        let place = |weekend: &[i8]| Place {
            country: "XX".to_owned(),
            language: "en".to_owned(),
            zone: BusinessZone::parse("Africa/Addis_Ababa").unwrap(),
            zone_name: "Africa/Addis_Ababa".to_owned(),
            rest: Rest {
                weekend: weekend.iter().copied().collect(),
                holidays: BTreeSet::from(["2027-05-03".to_owned()]),
            },
        };
        let usual = place(&[6, 7]);
        // The 3rd of May 2027 is a Monday, a holiday after a weekend.
        assert_eq!(usual.later(date("2027-04-30"), 1), Some(date("2027-05-04")));
        assert_eq!(
            usual.earlier(date("2027-05-04"), 1),
            Some(date("2027-04-30"))
        );
        assert_eq!(
            usual.earlier(date("2027-05-04"), 2),
            Some(date("2027-04-29"))
        );
        assert_eq!(
            usual.earlier(date("2027-05-02"), 0),
            Some(date("2027-05-02"))
        );
        let never = place(&[1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(never.later(date("2027-05-04"), 1), None);
        assert_eq!(never.earlier(date("2027-05-04"), 1), None);
    }
}
