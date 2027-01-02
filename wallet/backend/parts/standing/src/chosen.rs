// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of a module: the values that the documents deliver (`registers/settings`), with
//! what the institution has released in their place, and beside them the values of the country
//! pack. A law that the pack states always comes first; a module takes the stricter one.

use std::collections::BTreeMap;
use std::time::Duration;

use configuration::values::Setting;
use kit_contract::Value;
use kit_program::config::ConfigFault;

use crate::source::Release;

/// The values of one module.
pub struct Chosen {
    values: BTreeMap<String, Vec<String>>,
    release: Option<Release>,
}

/// The value without the marks between thousands: `1,000` and `2 000` are one number each.
fn joined(value: &str) -> String {
    let letters: Vec<char> = value.chars().collect();
    let digit = |at: Option<usize>| {
        at.and_then(|at| letters.get(at))
            .is_some_and(char::is_ascii_digit)
    };
    let mark = |at: usize| {
        let after = |by| at.checked_add(by);
        digit(at.checked_sub(1)) && [1, 2, 3].map(after).into_iter().all(digit) && !digit(after(4))
    };
    let kept = letters.iter().enumerate();
    let kept = kept
        .filter(|(at, letter)| !(matches!(letter, ',' | ' ' | '\u{a0}' | '\u{202f}') && mark(*at)));
    kept.map(|(_, letter)| *letter).collect()
}

/// The parts of a delivered value: `3 per day` and `10 per hour, 50 per day` have one and two.
fn parts(value: &str) -> Vec<String> {
    let value = joined(value);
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

/// A time as the register writes it, such as `30 s`; nothing for anything else.
#[must_use]
pub fn span(text: &str) -> Option<Duration> {
    let (count, unit) = number(text)?;
    // Nothing is nothing in every unit: `0–7 d` allows a bare zero.
    if (count, unit) == (0, "") {
        return Some(Duration::ZERO);
    }
    // What a register says after a semicolon explains the value.
    let unit = unit.split_whitespace().next()?.trim_end_matches(';');
    let count = u64::from(count);
    let seconds = match unit {
        "ms" => return Some(Duration::from_millis(count)),
        "s" => count,
        "min" => count.checked_mul(60)?,
        "h" => count.checked_mul(3600)?,
        "d" => count.checked_mul(DAY)?,
        // Its longest length, as for a month.
        "y" => count.checked_mul(366)?.checked_mul(DAY)?,
        _ => return None,
    };
    Some(Duration::from_secs(seconds))
}

/// The pieces of a value that is a sentence; see [`Chosen::shaped`].
pub struct Shaped {
    key: &'static str,
    pieces: Vec<String>,
}

impl Shaped {
    /// The number at this place.
    ///
    /// # Errors
    /// If something else stands there.
    pub fn count(&self, at: usize) -> Result<u32, ConfigFault> {
        let found = self.pieces.get(at).and_then(|piece| piece.parse().ok());
        found.ok_or(ConfigFault::Invalid(self.key, "a number"))
    }

    /// The time at this place.
    ///
    /// # Errors
    /// If something else stands there.
    pub fn span(&self, at: usize) -> Result<Duration, ConfigFault> {
        let found = self.pieces.get(at).and_then(|piece| span(piece));
        found.ok_or(ConfigFault::Invalid(self.key, "a length of time"))
    }

    /// The words at this place.
    #[must_use]
    pub fn text(&self, at: usize) -> Option<&str> {
        self.pieces.get(at).map(String::as_str)
    }
}

impl Chosen {
    /// Reads the register of a module.
    ///
    /// # Errors
    /// If the value is not of this kind.
    pub fn delivered(register: &str) -> Result<Self, ConfigFault> {
        let invalid = ConfigFault::Invalid("settings", "the register of the module");
        let read = || {
            let register: Value = serde_json::from_str(register).ok()?;
            let mut all = BTreeMap::new();
            for row in register.get("settings")?.as_array()? {
                let keys = row.get("keys")?.as_array()?;
                let text = row.get("default")?.as_str()?;
                let values = parts(text);
                let apart: Vec<&str> = text.split(';').collect();
                // A row for several settings has one value for each of them, or one for all.
                for (at, key) in keys.iter().enumerate() {
                    let own = if keys.len() > 1 && apart.len() == keys.len() {
                        parts(apart.get(at)?)
                    } else if keys.len() > 1 && values.len() == keys.len() {
                        vec![values.get(at)?.clone()]
                    } else {
                        values.clone()
                    };
                    all.insert(key.as_str()?.to_owned(), own);
                }
            }
            Some(Self {
                values: all,
                release: None,
            })
        };
        read().ok_or(invalid)
    }

    /// The same values with what this release says of the institution.
    ///
    /// # Errors
    /// If a released value cannot be read.
    pub fn released(register: &str, release: &Release) -> Result<Self, ConfigFault> {
        let mut chosen = Self::delivered(register)?;
        for (key, values) in &mut chosen.values {
            if let Some(own) = release.setting(key) {
                *values = parts(&own);
            }
        }
        chosen.release = Some(release.clone());
        Ok(chosen)
    }

    /// The register with what a country pack says today, before the institution chose anything.
    /// The pack is not checked: this is for tests of what reads the values.
    ///
    /// # Errors
    /// If the register or the pack cannot be read.
    #[cfg(any(test, feature = "testing"))]
    pub fn of_pack(register: &str, own: &str, base: Option<&str>) -> Result<Self, ConfigFault> {
        use std::sync::Arc;

        use configuration::sign::{Cell, KeyList};

        let invalid = || ConfigFault::Invalid("pack", "a country pack");
        let pack = configuration::pack::Pack::load(own.as_bytes(), base.map(str::as_bytes));
        let trust = KeyList {
            cell: Cell {
                id: kit_ids::CellId::parse("cel_01jv000000e00800000000000a")
                    .map_err(|_| invalid())?,
                institution: "ins_test".to_owned(),
                environment: "test".to_owned(),
            },
            keys: BTreeMap::new(),
            release_line: Vec::new(),
            loosen_wait: Duration::ZERO,
        };
        let pack = pack.map_err(|_| invalid())?;
        let clock = Arc::new(kit_ids::SystemClock);
        let never = Arc::new(crate::source::NoMovements);
        let reader = configuration::Reader::empty(pack, never, clock, Arc::new(trust));
        Self::released(register, &Release::of(&Arc::new(reader)))
    }

    /// The text of a country pack in which these keys have other values, for tests of what
    /// reads them.
    ///
    /// # Errors
    /// If the text is no pack or names one of the keys nowhere.
    #[cfg(any(test, feature = "testing"))]
    pub fn pack_with(own: &str, values: &[(&str, Value)]) -> Result<String, ConfigFault> {
        let invalid = || ConfigFault::Invalid("pack", "a country pack with these keys");
        let mut pack: Value = serde_json::from_str(own).map_err(|_| invalid())?;
        for (key, value) in values {
            let groups = pack.get_mut("groups").and_then(Value::as_object_mut);
            let rows = groups.into_iter().flat_map(|groups| groups.values_mut());
            let rows = rows.filter_map(Value::as_array_mut).flatten();
            let rows = rows.filter(|row| row.get("key").is_some_and(|own| own == key));
            let mut found = false;
            for row in rows {
                let members = row.as_object_mut().ok_or_else(invalid)?;
                members.insert("value".to_owned(), value.clone());
                found = true;
            }
            found.then_some(()).ok_or_else(invalid)?;
        }
        Ok(pack.to_string())
    }

    /// The value of the country pack, already with that of the institution where it is
    /// stricter; nothing where the pack states no rule.
    #[must_use]
    pub fn law(&self, key: &str) -> Option<Setting> {
        self.release.as_ref()?.law(key)
    }

    /// Whether the country says `none`, which is a word and no gap, and the institution has no
    /// value of its own. Without a release nobody has said it.
    #[must_use]
    pub fn law_says_none(&self, key: &str) -> bool {
        let free = |release: &Release| release.unlimited(key) && release.law(key).is_none();
        self.release.as_ref().is_some_and(free)
    }

    /// A number of the pack.
    #[must_use]
    pub fn law_number(&self, key: &str) -> Option<u32> {
        match self.law(key)? {
            Setting::Number(number) => u32::try_from(number).ok(),
            _ => None,
        }
    }

    /// An amount of the pack in minor units.
    #[must_use]
    pub fn law_amount(&self, key: &str) -> Option<i64> {
        match self.law(key)? {
            Setting::Number(number) => Some(number),
            _ => None,
        }
    }

    /// Whether the pack says yes.
    #[must_use]
    pub fn law_flag(&self, key: &str) -> Option<bool> {
        match self.law(key)? {
            Setting::Flag(flag) => Some(flag),
            _ => None,
        }
    }

    /// The word or the only word of a list of the pack.
    #[must_use]
    pub fn law_word(&self, key: &str) -> Option<String> {
        match self.law(key)? {
            Setting::Code(word) => Some(word),
            Setting::List(all) if all.len() == 1 => all.into_iter().next(),
            _ => None,
        }
    }

    /// The words of a list of the pack; none where it states no rule.
    #[must_use]
    pub fn law_words(&self, key: &str) -> Vec<String> {
        match self.law(key) {
            Some(Setting::List(all)) => all.into_iter().collect(),
            Some(Setting::Code(word)) => vec![word],
            _ => Vec::new(),
        }
    }

    /// A table of the pack.
    #[must_use]
    pub fn law_table(&self, key: &str) -> Option<serde_json::Value> {
        match self.law(key)? {
            Setting::Table(text) => serde_json::from_str(&text).ok(),
            _ => None,
        }
    }

    fn part(&self, key: &str, at: usize) -> Option<&str> {
        self.values.get(key)?.get(at).map(String::as_str)
    }

    /// The words at this place of a value.
    #[must_use]
    pub fn text_at(&self, key: &str, at: usize) -> Option<&str> {
        self.part(key, at)
    }

    /// The pieces of a sentence that stand at the places `{}` of this shape. What follows the
    /// last place belongs to its piece.
    ///
    /// # Errors
    /// If the value is no such sentence.
    pub fn shaped(&self, key: &'static str, shape: &str) -> Result<Shaped, ConfigFault> {
        let all = self.values.get(key).map_or(&[][..], Vec::as_slice);
        let text = all.join(", ");
        let read = || {
            let mut words = shape.split("{}");
            let mut rest = text.strip_prefix(words.next()?)?;
            let mut pieces = Vec::new();
            for word in words {
                let (piece, after) = if word.is_empty() {
                    (rest, "")
                } else {
                    rest.split_once(word)?
                };
                pieces.push(piece.to_owned());
                rest = after;
            }
            rest.is_empty().then_some(pieces)
        };
        let pieces = read().ok_or(ConfigFault::Invalid(key, "a sentence of its form"))?;
        Ok(Shaped { key, pieces })
    }

    /// The span at this place of a value.
    ///
    /// # Errors
    /// If the value is not of this kind.
    pub fn span(&self, key: &'static str) -> Result<Duration, ConfigFault> {
        let found = self.part(key, 0).and_then(span);
        found.ok_or(ConfigFault::Invalid(key, "a span"))
    }

    /// A span that may be given in months; a month stands for its longest length.
    ///
    /// # Errors
    /// If the value is not of this kind.
    pub fn months(&self, key: &'static str) -> Result<Duration, ConfigFault> {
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
    ///
    /// # Errors
    /// If the value is not of this kind.
    pub fn seconds(&self, key: &'static str) -> Result<u32, ConfigFault> {
        let seconds = u32::try_from(self.span(key)?.as_secs());
        seconds.map_err(|_| ConfigFault::Invalid(key, "a span"))
    }

    /// A number with at most one place after the point, in tenths.
    ///
    /// # Errors
    /// If the value is not of this kind.
    pub fn tenths(&self, key: &'static str) -> Result<u32, ConfigFault> {
        let read = |text: &str| {
            let text = text.trim_end_matches(['%', ' ']);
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
    ///
    /// # Errors
    /// If the value is not of this kind.
    pub fn metres(&self, key: &'static str) -> Result<u32, ConfigFault> {
        let read = |text: &str| match number(text)? {
            (count, "m") => Some(count),
            (count, "km") => count.checked_mul(1000),
            _ => None,
        };
        let found = self.part(key, 0).and_then(read);
        found.ok_or(ConfigFault::Invalid(key, "a length"))
    }

    /// The count at this place; a unit after it is not read.
    ///
    /// # Errors
    /// If the value is not of this kind.
    pub fn count_at(&self, key: &'static str, at: usize) -> Result<u32, ConfigFault> {
        let found = self.part(key, at).and_then(number);
        let found = found.ok_or(ConfigFault::Invalid(key, "a number"))?;
        Ok(found.0)
    }

    /// The amount at this place in minor units: a bare number is one already, as everywhere in
    /// the pack; `1,000 in the main unit` is one of a currency with so many places. Nothing
    /// where the value is no number, as `country value`.
    #[must_use]
    pub fn minor_at(&self, key: &str, at: usize, decimals: u8) -> Option<i64> {
        let (units, unit) = self.part(key, at).and_then(number)?;
        match unit {
            "" => Some(units.into()),
            "in the main unit" => {
                let whole = 10_i64.checked_pow(decimals.into())?;
                i64::from(units).checked_mul(whole)
            }
            _ => None,
        }
    }

    /// The span that stands after this word, as in `security 1 h, money 15 min`.
    ///
    /// # Errors
    /// If the value names no such span.
    pub fn span_of(&self, key: &'static str, word: &str) -> Result<Duration, ConfigFault> {
        let all = self.values.get(key).map_or(&[][..], Vec::as_slice);
        let named = |part: &String| {
            let (name, rest) = part.split_once(' ')?;
            (name == word).then(|| span(rest)).flatten()
        };
        let found = all.iter().find_map(named);
        found.ok_or(ConfigFault::Invalid(key, "a span for each name"))
    }

    /// The time of a key that has one for each name, such as `fraud 2 d, aml 5 d`. A name that is
    /// not set keeps its usual time; a business day counts as a calendar day, which is earlier.
    ///
    /// # Errors
    /// If the name is set and its value is no time, or none at all.
    pub fn span_named(
        &self,
        key: &'static str,
        word: &str,
        usual: Duration,
    ) -> Result<Duration, ConfigFault> {
        let all = self.values.get(key).map_or(&[][..], Vec::as_slice);
        let set = all.iter().find_map(|part| {
            let (name, rest) = part.trim().split_once(' ')?;
            (name == word).then_some(rest)
        });
        let Some(set) = set else { return Ok(usual) };
        let days = number(set).filter(|(_, unit)| *unit == "bd");
        let days = days.map(|(days, _)| Duration::from_secs(u64::from(days).saturating_mul(DAY)));
        let found = days.or_else(|| span(set)).filter(|time| !time.is_zero());
        found.ok_or(ConfigFault::Invalid(key, "a span for each name"))
    }

    /// The number of a key that has one for each name, such as `medium 30, high 60`. A name that
    /// is not set keeps its usual number.
    ///
    /// # Errors
    /// If the name is set and its value is no number.
    pub fn count_named(
        &self,
        key: &'static str,
        word: &str,
        usual: u32,
    ) -> Result<u32, ConfigFault> {
        let all = self.values.get(key).map_or(&[][..], Vec::as_slice);
        let set = all.iter().find_map(|part| {
            let (name, rest) = part.trim().split_once(' ')?;
            (name == word).then_some(rest)
        });
        let Some(set) = set else { return Ok(usual) };
        let found = number(set).filter(|(_, unit)| unit.is_empty());
        let found = found.map(|(count, _)| count);
        found.ok_or(ConfigFault::Invalid(key, "a number for each name"))
    }

    /// Both numbers of a value such as `3 per 10 min and 8 per 24 h`.
    ///
    /// # Errors
    /// If the value is not of this kind.
    pub fn both(&self, key: &'static str) -> Result<(u32, u32), ConfigFault> {
        let halves = self.part(key, 0).and_then(|text| text.split_once(" and "));
        let count = |text| number(text).map(|(count, _)| count);
        let found = halves.and_then(|(one, two)| count(one).zip(count(two)));
        found.ok_or(ConfigFault::Invalid(key, "two numbers"))
    }

    /// All words of a list; a value that is only described, as `delivered list`, has none.
    #[must_use]
    pub fn words(&self, key: &str) -> Vec<String> {
        let all = self.values.get(key).map_or(&[][..], Vec::as_slice);
        let word = |part: &&String| !part.starts_with("delivered ") && *part != "none";
        let snake = |part: &String| part.replace(' ', "_");
        all.iter().filter(word).map(snake).collect()
    }

    /// The first count.
    ///
    /// # Errors
    /// If the value is not of this kind.
    pub fn count(&self, key: &'static str) -> Result<u32, ConfigFault> {
        self.count_at(key, 0)
    }

    /// Every number of a value, for example the days of `3, 10 and 20 days after due date`;
    /// `none` has none.
    ///
    /// # Errors
    /// If the value names neither a number nor `none`.
    pub fn numbers(&self, key: &'static str) -> Result<Vec<u32>, ConfigFault> {
        let all = self
            .values
            .get(key)
            .ok_or(ConfigFault::Invalid(key, "numbers"))?;
        let words = all.iter().flat_map(|part| part.split_whitespace());
        let found: Vec<u32> = words.filter_map(|word| word.parse().ok()).collect();
        if found.is_empty() && all.first().is_none_or(|word| word != "none") {
            return Err(ConfigFault::Invalid(key, "numbers"));
        }
        Ok(found)
    }

    /// A size in bytes, given in `KB` or `MB` of 1,024, or in `KiB` or `MiB`.
    ///
    /// # Errors
    /// If the value is not of this kind.
    pub fn bytes(&self, key: &'static str) -> Result<u64, ConfigFault> {
        let read = |text: &str| match number(text)? {
            (count, "KB" | "KiB") => u64::from(count).checked_mul(1_024),
            (count, "MB" | "MiB") => u64::from(count).checked_mul(1_024 * 1_024),
            _ => None,
        };
        let found = self.part(key, 0).and_then(read);
        found.ok_or(ConfigFault::Invalid(key, "a size"))
    }

    /// All spans of a plan, as far as they are spans.
    #[must_use]
    pub fn spans(&self, key: &'static str) -> Vec<Duration> {
        let all = self.values.get(key).map_or(&[][..], Vec::as_slice);
        all.iter().filter_map(|part| span(part)).collect()
    }

    /// The minutes of the day of a list of times.
    ///
    /// # Errors
    /// If the value is not of this kind.
    pub fn minutes(&self, key: &'static str) -> Result<Vec<u32>, ConfigFault> {
        let all = self.values.get(key).map_or(&[][..], Vec::as_slice);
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
    ///
    /// # Errors
    /// If the value is not of this kind.
    pub fn word(&self, key: &'static str) -> Result<&str, ConfigFault> {
        self.part(key, 0).ok_or(ConfigFault::Invalid(key, "a word"))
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
            {"keys": ["a.years"], "default": "high 1 y, low 5 y"},
            {"keys": ["a.times"], "default": "06:00, 18:30"},
            {"keys": ["a.plan"], "default": "5 s, 2 min, then every 30 min"},
            {"keys": ["a.size"], "default": "10 MB"},
            {"keys": ["a.wait"], "default": "4 h; a country pack may ask for more"},
            {"keys": ["a.none"], "default": "none"},
            {"keys": ["a.days"], "default": "3, 10 and 20 days after due date"}]}"#;
        let chosen = Chosen::delivered(register).unwrap();
        assert_eq!(chosen.seconds("a.span").unwrap(), 15_552_000);
        assert_eq!(chosen.count_at("a.limit", 1).unwrap(), 50);
        assert_eq!(chosen.count("a.first").unwrap(), 3);
        assert_eq!(chosen.seconds("a.second").unwrap(), 86_400);
        assert_eq!(chosen.count("a.too").unwrap(), 0);
        assert_eq!(chosen.span("a.too").unwrap(), Duration::ZERO);
        assert_eq!(chosen.seconds("a.wait").unwrap(), 14_400);
        assert!(chosen.span("a.first").is_err());
        assert_eq!(chosen.word("a.word").unwrap(), "stop");
        let years = chosen.span_of("a.years", "low").unwrap();
        assert_eq!(years, Duration::from_secs(1830 * DAY));
        assert_eq!(chosen.minutes("a.times").unwrap(), [360, 1110]);
        assert_eq!(chosen.spans("a.plan").len(), 2);
        assert_eq!(chosen.bytes("a.size").unwrap(), 10_485_760);
        assert!(chosen.bytes("a.span").is_err());
        assert_eq!(chosen.numbers("a.days").unwrap(), [3, 10, 20]);
        assert_eq!(chosen.numbers("a.none").unwrap(), [0; 0]);
        assert!(chosen.numbers("a.word").is_err());
        assert!(chosen.span("a.word").is_err());
        assert!(chosen.count("a.unknown").is_err());
    }

    fn of_pack(own: &str, base: Option<&str>) -> Chosen {
        Chosen::of_pack(r#"{"settings": []}"#, own, base).unwrap()
    }

    // Verifies: CFG-100, CFG-113.
    #[test]
    fn the_days_without_business_are_those_of_the_pack() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let own = include_str!("../../../../countries/xu/pack.json");
        let place = |own: &str| {
            let chosen = of_pack(own, Some(base));
            crate::Place::of(chosen.release.as_ref().unwrap())
        };
        let day = |text: &str| kit_ids::CalendarDate::parse(text).unwrap();
        let usual = place(own).unwrap();
        // `holidays.list` names a Monday, `calendar.weekend` the Saturday and the Sunday.
        assert!(!usual.business(day("2027-05-03")) && usual.business(day("2027-05-04")));
        assert!(!usual.business(day("2027-05-01")) && !usual.business(day("2027-05-02")));
        let moved = own.replace("2027-05-03", "2027-05-04");
        assert!(place(&moved).unwrap().business(day("2027-05-03")));
        // A day that does not exist makes no calendar with fewer days.
        assert!(place(&own.replace("2027-05-03", "2027-05-33")).is_err());
    }

    #[test]
    fn the_rules_for_deceived_customers_are_read_with_their_units() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let with = of_pack(
            include_str!("../../../../countries/xu/pack.json"),
            Some(base),
        );
        assert_eq!(with.law_flag("tricked.refund"), Some(true));
        assert_eq!(with.law_number("tricked.reportDays"), Some(90));
        assert_eq!(with.law_number("tricked.decideDays"), Some(10));
        assert_eq!(with.law_number("tricked.refundHours"), Some(48));
        assert_eq!(with.law_amount("tricked.refundMax"), Some(8_500_000));
        assert_eq!(with.law_amount("tricked.excessMax"), Some(10_000));
        assert_eq!(with.law_number("tricked.receiverShare"), Some(50));
        // The same way for the age of a model that a connector may use (`CNX-072`).
        assert_eq!(with.law_number("aml.modelReviewMonths"), Some(12));
        let mut reasons = with.law_words("tricked.refusalReasons");
        reasons.sort();
        assert_eq!(reasons, ["gross_negligence", "late_report", "own_fraud"]);
        let without = of_pack(include_str!("../../../../countries/xt/pack.json"), None);
        assert_eq!(without.law_flag("tricked.refund"), Some(false));
        // "None" is no rule, never a zero.
        assert_eq!(without.law_number("tricked.reportDays"), None);
        assert_eq!(without.law_amount("tricked.refundMax"), None);
    }

    #[test]
    fn reports_of_cash_yearly_charges_and_data_of_both_parties_are_read() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let with = of_pack(
            include_str!("../../../../countries/xu/pack.json"),
            Some(base),
        );
        assert_eq!(with.law_number("aml.cashReportDays"), Some(15));
        let person = with.law_amount("aml.cashReportThresholdPerson");
        assert_eq!(person, Some(1_000_000));
        let business = with.law_amount("aml.cashReportThresholdBusiness");
        assert_eq!(business, Some(1_000_000));
        assert_eq!(with.law_flag("fees.yearlyStatement"), Some(true));
        let rules = with.law_words("transfers.partyData");
        assert_eq!(rules.len(), 1);
        assert!(
            rules
                .iter()
                .all(|r| r.starts_with("cross_border:any:payer.name+"))
        );
        let without = of_pack(include_str!("../../../../countries/xt/pack.json"), None);
        let business = without.law_amount("aml.cashReportThresholdBusiness");
        assert_eq!(business, Some(70_000));
        assert_eq!(without.law_flag("fees.yearlyStatement"), Some(false));
        let none = without.law_words("transfers.partyData");
        assert!(none.iter().all(|word| word == "none"));
    }

    fn delivered(register: &str) -> Chosen {
        Chosen::delivered(register).unwrap()
    }

    #[test]
    fn the_delivered_values_of_trust_are_read() {
        let trust = delivered(include_str!("../../../../registers/settings/trust.json"));
        let hours = |key| trust.span(key).unwrap().as_secs().div_euclid(3600);
        assert_eq!(hours("trust.loosenWait"), 24);
        assert_eq!(hours("trust.reportWindow"), 400 * 24);
        assert_eq!(hours("trust.reportDeadline"), 2);
        assert_eq!(hours("trust.keepWindow"), 24);
        assert_eq!(hours("trust.keepTime"), 24);
        assert_eq!(hours("trust.noticeLife"), 30 * 24);
        assert_eq!(trust.seconds("trust.warningPause").unwrap(), 10);
        assert_eq!(trust.count("trust.trustedMinLevel").unwrap(), 2);
        assert_eq!(trust.count("trust.trustedFor").unwrap(), 5);
        assert_eq!(trust.count("trust.keepPerReporter").unwrap(), 2);
        assert_eq!(trust.count("trust.noticeMax").unwrap(), 2);
        assert_eq!(trust.tenths("trust.warningShare").unwrap(), 20);
        // Nothing is kept at a receiver and nobody waits until somebody says so.
        assert_eq!(trust.word("trust.keepAtReceiver").unwrap(), "off");
        assert_eq!(trust.word("trust.firstPaymentWait").unwrap(), "0");
    }

    #[test]
    fn amounts_are_read_in_minor_units_and_words_are_no_amount() {
        let of = |text| delivered(text);
        let payments = of(include_str!("../../../../registers/settings/payments.json"));
        assert_eq!(payments.minor_at("payment.debitMax", 0, 2), Some(100_000));
        assert_eq!(payments.minor_at("payment.debitMax", 0, 0), Some(1_000));
        assert_eq!(payments.count("payment.debitNotice").unwrap(), 1);
        // No program pays for anybody until an institution says so.
        assert_eq!(payments.count("payment.programsMax").unwrap(), 0);
        let answer = payments.span("payment.programAnswerTime").unwrap();
        assert_eq!(answer.as_secs(), 900);
        let own = r#"{"settings": [{"keys": ["a.most"], "default": "2 500"},
            {"keys": ["a.odd"], "default": "5 crates"}]}"#;
        assert_eq!(of(own).minor_at("a.most", 0, 2), Some(2_500));
        assert_eq!(of(own).minor_at("a.odd", 0, 2), None);
        // What a country or a product has to say is not known until it is said.
        let agents = of(include_str!("../../../../registers/settings/agents.json"));
        for key in [
            "agent.floatLowMinimum",
            "agent.differenceAlert",
            "agent.payerIdThreshold",
            "agent.cashOutIdThreshold",
            "agent.cashClassThresholds",
        ] {
            assert_eq!(agents.minor_at(key, 0, 2), None, "{key}");
        }
        let merchants = of(include_str!(
            "../../../../registers/settings/merchants.json"
        ));
        let key = "merchant.presentedNoApprovalMax";
        assert_eq!(merchants.minor_at(key, 0, 2), None);
        let support = of(include_str!("../../../../registers/settings/support.json"));
        let none = support.minor_at("support.compensationMax", 0, 2);
        assert_eq!(none, None);
        assert!(support.count("support.reopenTime").is_err());
    }

    #[test]
    fn the_delivered_values_of_cards_allow_no_money() {
        let cards = delivered(include_str!("../../../../registers/settings/cards.json"));
        for key in ["card.standInPaymentMax", "card.standInDayMax"] {
            assert_eq!(cards.minor_at(key, 0, 2), Some(0), "{key}");
        }
        for key in ["card.topupDayMax", "card.topupCardMax", "card.newCardMax"] {
            assert_eq!(cards.minor_at(key, 0, 2), None, "{key}");
        }
        assert_eq!(cards.count("card.maxPerPerson").unwrap(), 5);
        assert_eq!(cards.count("card.activationAttempts").unwrap(), 3);
        assert_eq!(cards.word("card.onlineFallback").unwrap(), "refuse");
        assert_eq!(cards.word("card.provisionalCredit").unwrap(), "off");
        assert_eq!(cards.words("card.delayedCategories"), ["gambling"]);
        // As delivered no card goes to a branch.
        assert!(cards.words("card.branches").is_empty(), "a branch");
        let long = cards.words("card.longHoldCategories");
        assert_eq!(long, ["hotels", "car_hire"]);
        // Without a partner there is no cash with a code.
        assert!(cards.words("card.cashPartner").is_empty(), "a partner");
        assert_eq!(cards.minor_at("card.cashStep", 0, 2), Some(5_000));
        for (key, minutes) in [
            ("card.cashLifetime", 24 * 60),
            ("card.cashAttemptWindow", 60),
            ("card.cashReportTime", 5),
        ] {
            assert_eq!(
                cards.span(key).unwrap(),
                Duration::from_mins(minutes),
                "{key}"
            );
        }
        assert_eq!(cards.count("card.cashAttempts").unwrap(), 3);
        assert_eq!(cards.count("card.cashMachineAttempts").unwrap(), 10);
    }

    #[test]
    fn the_delivered_values_of_messages_are_read() {
        let register = include_str!("../../../../registers/settings/messages.json");
        let messages = delivered(register);
        let expiry = |topic| messages.span_of("message.expiry", topic).unwrap();
        assert_eq!(expiry("security"), Duration::from_hours(1));
        assert_eq!(expiry("money"), Duration::from_mins(15));
        assert_eq!(expiry("service"), Duration::from_hours(24));
        assert_eq!(expiry("offers"), Duration::from_hours(72));
        assert!(messages.span_of("message.expiry", "other").is_err());
        assert_eq!(messages.both("message.codeLimit").unwrap(), (3, 8));
        assert!(messages.both("message.pushWait").is_err());
        let quiet = messages.minutes("message.quietHours").unwrap();
        assert_eq!(quiet, [21 * 60, 8 * 60]);
        assert_eq!(messages.seconds("message.pushWait").unwrap(), 60);
        let lifetime = messages.seconds("message.emailCodeLifetime");
        assert_eq!(lifetime.unwrap(), 1_800);
        for (key, count) in [
            ("message.offersPerDay", 2),
            ("message.maxSmsParts", 3),
            ("message.bulkRate", 20),
            ("message.bulkFailShare", 20),
            ("message.resendLimit", 3),
            ("message.emailCodeTries", 5),
            ("message.pushFailures", 3),
        ] {
            assert_eq!(messages.count(key).unwrap(), count, "{key}");
        }
    }

    #[test]
    fn the_delivered_values_of_the_work_of_staff_are_read() {
        let register = include_str!("../../../../registers/settings/operations.json");
        let ops = delivered(register);
        for (key, seconds) in [
            ("ops.customerViewLifetime", 900),
            ("ops.claimIdleTimeout", 1_800),
            ("ops.escalateBefore", 7_200),
            ("ops.exportFileLifetime", 86_400),
        ] {
            assert_eq!(ops.seconds(key).unwrap(), seconds, "{key}");
        }
        for (key, count) in [
            ("ops.searchMaxResults", 20),
            ("ops.searchDailyMax", 200),
            ("ops.deadlineAmber", 25),
            ("ops.amountTries", 2),
            ("ops.exportMaxRows", 10_000),
            ("ops.bulkMaxRows", 5_000),
        ] {
            assert_eq!(ops.count(key).unwrap(), count, "{key}");
        }
        assert_eq!(ops.word("ops.customerViewVisibility").unwrap(), "all");
    }
}
