// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Country packs (CFG-060 to 066). A file is read strictly and every fault is returned with
//! its place. A value that a pack and its base lack is nothing: it is never taken from another
//! country.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::checks::Documents;
use crate::keys::{KEYS, Mark, known};
use crate::sign::Trust;
use crate::values::{PackValue, Rule, Setting};

type Values = BTreeMap<String, Vec<PackValue>>;

/// The values of one country pack with its regions and its base.
#[derive(Clone, Debug, Default)]
pub struct Pack {
    /// The country.
    pub country: String,
    /// The version of the pack.
    pub version: String,
    values: Values,
    /// Keys for which the pack states that no rule exists.
    none: BTreeSet<String>,
    places: BTreeMap<String, Values>,
    base: Option<Box<Pack>>,
    named_base: Option<String>,
}

const MEMBERS: &[&str] = &[
    "key",
    "value",
    "unit",
    "direction",
    "place",
    "evidence",
    "source",
    "appliesFrom",
    "readOn",
    "verified",
    "verifiedBy",
    "verifiedOn",
];

fn text<'a>(object: &'a Map<String, Value>, name: &str) -> &'a str {
    object.get(name).and_then(Value::as_str).unwrap_or("")
}

fn is_date(text: &str) -> bool {
    kit_ids::CalendarDate::parse(text).is_ok()
}

fn direction(rule: Rule) -> &'static str {
    match rule {
        Rule::Max => "max",
        Rule::Min => "min",
        Rule::Fixed => "fixed",
        Rule::MayAdd => "set",
        Rule::Free => "free",
    }
}

/// One entry: its key and value, or nothing where it states that no rule exists.
fn entry(one: &Value, at: &str, faults: &mut Vec<String>) -> Option<(String, Option<PackValue>)> {
    let Some(entry) = one.as_object() else {
        faults.push(format!("{at}: not an object"));
        return None;
    };
    let name = text(entry, "key");
    let at = format!("{at}.{name}");
    let mut fault = |what: &str| faults.push(format!("{at}: {what}"));
    for member in entry.keys().filter(|m| !MEMBERS.contains(&m.as_str())) {
        fault(&format!("unknown member {member}"));
    }
    let Some(key) = known(name) else {
        fault("unknown key");
        return None;
    };
    if text(entry, "direction") != direction(key.rule) {
        fault("direction");
    }
    for member in ["unit", "evidence"] {
        if text(entry, member).is_empty() {
            fault(member);
        }
    }
    let empty = Map::new();
    let source = entry
        .get("source")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    for member in ["title", "section"] {
        if text(source, member).is_empty() {
            fault("source");
        }
    }
    if !is_date(text(entry, "readOn")) {
        fault("readOn");
    }
    let from = text(entry, "appliesFrom");
    if !from.is_empty() && !is_date(from) {
        fault("appliesFrom");
    }
    let raw = entry.get("value").unwrap_or(&Value::Null);
    if raw.as_str() == Some("none") {
        return Some((name.to_owned(), None));
    }
    let table = key.table && (raw.is_object() || raw.is_array());
    let value = if table {
        Some(Setting::Table(crate::json::canonical(raw)))
    } else {
        Setting::read(key.rule, raw)
    };
    let Some(value) = value else {
        fault("value");
        return None;
    };
    let verified = text(entry, "verified") != "no"
        && !text(entry, "verifiedBy").is_empty()
        && is_date(text(entry, "verifiedOn"));
    let found = PackValue {
        value,
        unit: text(entry, "unit").to_owned(),
        from: from.to_owned(),
        verified,
        source: (
            text(source, "title").to_owned(),
            text(source, "section").to_owned(),
            text(entry, "readOn").to_owned(),
        ),
    };
    Some((name.to_owned(), Some(found)))
}

fn groups(file: &Value, at: &str, none: &mut BTreeSet<String>, faults: &mut Vec<String>) -> Values {
    let mut values = Values::new();
    let Some(groups) = file.get("groups").and_then(Value::as_object) else {
        faults.push(format!("{at}: groups"));
        return values;
    };
    for (group, entries) in groups {
        let at = format!("{at}.{group}");
        let Some(entries) = entries.as_array() else {
            faults.push(format!("{at}: not a list"));
            continue;
        };
        for one in entries {
            match entry(one, &at, faults) {
                Some((key, Some(value))) => {
                    let of_key = values.entry(key.clone()).or_default();
                    if of_key.iter().any(|v| v.from == value.from) {
                        faults.push(format!("{at}.{key}: twice"));
                    }
                    of_key.push(value);
                }
                Some((key, None)) => {
                    none.insert(key);
                }
                None => {}
            }
        }
    }
    values
}

/// Every key with its levels.
fn every_key() -> impl Iterator<Item = String> {
    KEYS.iter().flat_map(|k| {
        let levels: &[&str] = if k.name.contains("<n>") {
            &["0", "1", "2", "3"]
        } else {
            &[""]
        };
        levels.iter().map(|n| k.name.replace("<n>", n))
    })
}

fn on<'a>(values: &'a Values, key: &str, day: &str) -> Option<&'a PackValue> {
    let applies = values.get(key)?.iter().filter(|v| v.from.as_str() <= day);
    applies.max_by(|a, b| a.from.cmp(&b.from))
}

impl Pack {
    /// Reads one `pack.json`.
    ///
    /// # Errors
    /// Every fault with its place.
    pub fn read(bytes: &[u8]) -> Result<Self, Vec<String>> {
        let file =
            crate::json::parse(bytes).ok_or_else(|| vec!["pack: not strict JSON".to_owned()])?;
        let mut faults = Vec::new();
        let head = |name: &str| {
            file.get(name)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let mut none = BTreeSet::new();
        let version = head("packVersion");
        if version.is_empty() {
            faults.push("pack: packVersion".to_owned());
        }
        let values = groups(&file, "pack", &mut none, &mut faults);
        let mut places = BTreeMap::new();
        for (place, held) in file
            .get("places")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let values = groups(held, place, &mut BTreeSet::new(), &mut faults);
            places.insert(place.clone(), values);
        }
        let named_base = file.get("base").and_then(Value::as_str).map(str::to_owned);
        if !faults.is_empty() {
            return Err(faults);
        }
        Ok(Self {
            country: head("country"),
            version,
            values,
            none,
            places,
            base: None,
            named_base,
        })
    }

    /// Reads a pack with the base that it names, and demands every key of the table from the
    /// two together.
    ///
    /// # Errors
    /// Every fault with its place: a base that is missing, not the one named or has a base of
    /// its own; a key that neither holds.
    pub fn load(bytes: &[u8], base: Option<&[u8]>) -> Result<Self, Vec<String>> {
        let mut pack = Self::read(bytes)?;
        let mut faults = Vec::new();
        match (&pack.named_base, base) {
            (None, None) => {}
            (Some(name), Some(bytes)) => {
                let base = Self::read(bytes)?;
                if base.named_base.is_some() {
                    faults.push("base: has a base of its own".to_owned());
                }
                if *name != format!("{} {}", base.country, base.version) {
                    faults.push("base: not the one named".to_owned());
                }
                pack.base = Some(Box::new(base));
            }
            _ => faults.push("base: missing or not named".to_owned()),
        }
        if pack.country.is_empty() {
            faults.push("pack: country".to_owned());
        }
        faults.extend(
            every_key()
                .filter(|key| !pack.states(key))
                .map(|key| format!("pack.{key}: missing")),
        );
        faults.extend(pack.proofs_left().err());
        if faults.is_empty() {
            Ok(pack)
        } else {
            Err(faults)
        }
    }

    /// `IDN-131`: with every way of proof that the country, its base or one of its places
    /// forbids, each purpose keeps a permitted way; otherwise the pack is refused here.
    fn proofs_left(&self) -> Result<(), String> {
        const KEY: &str = "authentication.factorsForbidden";
        let base = self.base.as_ref().map(|base| &base.values);
        let held = [Some(&self.values), base].into_iter().flatten();
        let forbidden: BTreeSet<String> = held
            .chain(self.places.values())
            .filter_map(|values| values.get(KEY))
            .flatten()
            .filter_map(|held| match &held.value {
                Setting::List(words) => Some(words.iter().cloned()),
                _ => None,
            })
            .flatten()
            .collect();
        let forbidden: Vec<String> = forbidden.into_iter().collect();
        identity::check_factors(&forbidden)
            .map(drop)
            .map_err(|purpose| format!("pack.{KEY}: no way left: {purpose}"))
    }

    fn states(&self, key: &str) -> bool {
        self.values.contains_key(key)
            || self.none.contains(key)
            || self.base.as_ref().is_some_and(|b| b.states(key))
    }

    /// Whether the pack, or its base where the pack is silent, says `none` for this key.
    #[must_use]
    pub fn unlimited(&self, key: &str) -> bool {
        let inherited = || self.base.as_ref().is_some_and(|base| base.unlimited(key));
        self.none.contains(key) || (!self.values.contains_key(key) && inherited())
    }

    /// The value of the country that applies on a day.
    #[must_use]
    pub fn on(&self, key: &str, day: &str) -> Option<&PackValue> {
        on(&self.values, key, day).or_else(|| {
            // What the pack states itself, also as `none`, replaces the base.
            let base = self.base.as_ref().filter(|_| !self.none.contains(key));
            base.and_then(|b| b.on(key, day))
        })
    }

    /// The pack that holds the value of a key: this one or its base (CFG-066).
    #[must_use]
    pub fn holder(&self, key: &str, day: &str) -> Option<&str> {
        if on(&self.values, key, day).is_some() {
            return Some(&self.country);
        }
        self.on(key, day)?;
        self.base.as_ref().map(|b| b.country.as_str())
    }

    /// The value for a region of this country (CFG-063): the stricter of the region and the
    /// country, for a fixed key that of the region. A key of the home country ignores places.
    #[must_use]
    pub fn at(&self, key: &str, day: &str, place: &str) -> Option<&PackValue> {
        let country = self.on(key, day);
        let Some(known) = known(key).filter(|k| k.mark != Mark::Home) else {
            return country;
        };
        let region = self.places.get(place).and_then(|v| on(v, key, day));
        match (country, region) {
            (Some(c), Some(r)) => {
                let stricter = known.rule == Rule::Fixed || r.value.keeps(known.rule, &c.value);
                Some(if stricter { r } else { c })
            }
            (c, r) => r.or(c),
        }
    }

    /// Whether a region of this country has a pack of its own values or takes the country's.
    pub fn regions(&self) -> impl Iterator<Item = &str> {
        self.places.keys().map(String::as_str)
    }

    /// The keys whose value of a day nobody has confirmed.
    pub fn unverified(&self, day: &str) -> impl Iterator<Item = String> {
        every_key().filter(move |key| self.on(key, day).is_some_and(|v| !v.verified))
    }

    /// The keys whose value a newer pack changes, removes or adds, with the day from which the
    /// new one applies (CFG-062).
    #[must_use]
    pub fn differences(&self, newer: &Self, day: &str) -> Vec<(String, String)> {
        let value = |p: &Self, k: &str| p.on(k, day).map(|v| (v.value.clone(), v.from.clone()));
        every_key()
            .filter_map(|key| {
                let (old, new) = (value(self, &key), value(newer, &key));
                (old != new).then(|| (key, new.map_or_else(String::new, |n| n.1)))
            })
            .collect()
    }
}

/// The value of a key that a person, outlet or seller of a place gets, from the home country
/// and the pack of the place (CFG-063).
#[must_use]
pub fn placed<'a>(
    home: &'a Pack,
    of_place: &'a Pack,
    key: &str,
    day: &str,
) -> Option<&'a PackValue> {
    let held = known(key)?;
    let own = home.on(key, day);
    if held.mark == Mark::Home {
        return own;
    }
    match (own, of_place.on(key, day)) {
        (Some(h), Some(p)) => {
            let stricter = held.rule == Rule::Fixed || p.value.keeps(held.rule, &h.value);
            Some(if stricter { p } else { h })
        }
        // Where the place states nothing, nothing is borrowed for it, except a bound of the
        // home country, which also holds there.
        (h, p) => p.or_else(|| h.filter(|_| matches!(held.rule, Rule::Max | Rule::Min))),
    }
}

/// A pack file with the signature of the release line.
pub type SignedFile<'a> = (&'a [u8], &'a [u8]);

impl Pack {
    /// [`Pack::load`] for files of a release: each must carry the signature of the release
    /// line, the base too (CFG-060, 066).
    ///
    /// # Errors
    /// The file whose signature does not hold, or every fault of the packs.
    pub fn load_signed(
        file: SignedFile<'_>,
        base: Option<SignedFile<'_>>,
        trust: &dyn Trust,
    ) -> Result<Self, Vec<String>> {
        for (name, (bytes, signature)) in
            core::iter::once(("pack", file)).chain(base.map(|b| ("base", b)))
        {
            if !trust.pack_signed(bytes, signature) {
                return Err(vec![format!("{name}: signature")]);
            }
        }
        Self::load(file.0, base.map(|b| b.0))
    }

    /// This pack while the institution has not moved to it: a bound of the earlier pack that
    /// this one drops or loosens still holds (CFG-062).
    #[must_use]
    pub fn held_to(&self, previous: &Self) -> Self {
        let mut held = self.clone();
        for key in every_key() {
            let Some(known) = known(&key) else { continue };
            // An earlier value counts from its own date, so later dates are kept too.
            let earlier = previous.values.get(&key).into_iter().flatten().cloned();
            let earlier: Vec<PackValue> = earlier.collect();
            let base = previous.base.as_ref().and_then(|b| b.values.get(&key));
            let earlier = if earlier.is_empty() {
                base.cloned().unwrap_or_default()
            } else {
                earlier
            };
            for old in earlier {
                let new = self.on(&key, &old.from);
                let kept = new.is_some_and(|new| new.value.keeps(known.rule, &old.value));
                if !kept && known.rule != Rule::Free {
                    let of_key = held.values.entry(key.clone()).or_default();
                    of_key.retain(|v| v.from != old.from);
                    of_key.push(old);
                    held.none.remove(&key);
                }
            }
        }
        held
    }
}

/// A value of the institution or a product that a newer pack no longer allows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackChange {
    /// The key.
    pub key: String,
    /// The day from which the new value applies; empty where it applies at once.
    pub from: String,
    /// The documents, `kind.name`, whose value is not allowed then.
    pub not_allowed: Vec<String>,
}

/// What a newer pack changes for this institution (CFG-062).
#[must_use]
pub fn changes(old: &Pack, newer: &Pack, documents: &Documents, day: &str) -> Vec<PackChange> {
    old.differences(newer, "9999-12-31")
        .into_iter()
        .map(|(key, from)| {
            let applies = if from.is_empty() { day } else { &from };
            let bound = newer.on(&key, applies).zip(known(&key));
            let not_allowed = documents
                .iter()
                .filter(|(_, document)| {
                    let own = document.get("values").and_then(|v| v.get(&key));
                    bound.is_some_and(|(bound, known)| {
                        own.and_then(|own| Setting::read(known.rule, own))
                            .is_some_and(|own| !own.keeps(known.rule, &bound.value))
                    })
                })
                .map(|((kind, name), _)| format!("{kind}.{name}"))
                .collect();
            PackChange {
                key,
                from,
                not_allowed,
            }
        })
        .collect()
}
