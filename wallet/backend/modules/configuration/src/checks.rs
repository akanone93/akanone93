// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The checks of documents before approval and before use (CFG-030 to 035). Every check
//! returns all findings with their place.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::contrast::too_faint;
use crate::schema::{faults, schema};
use crate::settings;
use crate::values::{Effective, Level, Pack, Rule, Setting, resolve, rule};

/// Documents by kind and name.
pub type Documents = BTreeMap<(String, String), Value>;

/// What a check found.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    /// The check.
    pub code: &'static str,
    /// Whether it forbids approval; otherwise it is only to be looked at.
    pub failed: bool,
    /// Kind, name and path.
    pub place: String,
}

fn fail(found: &mut Vec<Finding>, code: &'static str, kind: &str, name: &str, path: &str) {
    let place = format!("{kind}.{name}.{path}");
    found.push(Finding {
        code,
        failed: true,
        place,
    });
}

/// Checks of one document by itself: kind and schema.
pub fn shape(kind: &str, name: &str, value: &Value, found: &mut Vec<Finding>) {
    match schema(kind) {
        None => fail(found, "unknown_kind", kind, name, "kind"),
        Some(schema) => {
            for path in faults(&schema, value) {
                fail(found, "schema", kind, name, &path);
            }
            for network in unread_cut_offs(kind, value) {
                fail(found, "schema", kind, name, &format!("cutOffs.{network}"));
            }
        }
    }
}

/// The networks whose cut-off time cannot be read. Money over them would be refused in silence.
fn unread_cut_offs<'a>(kind: &str, document: &'a Value) -> impl Iterator<Item = &'a str> {
    let of_kind = (kind == "calendar").then(|| document.get("cutOffs")?.as_object());
    let times = of_kind.flatten().into_iter().flatten();
    times
        .filter(|(_, time)| !time.as_str().is_some_and(crate::calendar::is_cut_off))
        .map(|(network, _)| network.as_str())
}

/// The institution document of a set.
fn institution(all: &Documents) -> Option<&Value> {
    all.iter()
        .find(|((kind, _), _)| kind == "institution")
        .map(|(_, v)| v)
}

fn setting_of(document: &Value, key: &str, rule: Rule) -> Option<Setting> {
    Setting::read(rule, document.get("values")?.get(key)?)
}

/// The value of a key from the levels that these documents have.
#[must_use]
pub fn effective(
    key: &str,
    product: Option<&str>,
    day: &str,
    pack: &Pack,
    all: &Documents,
) -> Option<Effective> {
    let (rule, _) = rule(key)?;
    let country = pack.on(key, day).map(|v| (Level::Country, v.value.clone()));
    let institution = institution(all)
        .and_then(|d| setting_of(d, key, rule))
        .map(|v| (Level::Institution, v));
    let product = product
        .and_then(|code| all.get(&("products".to_owned(), code.to_owned())))
        .and_then(|d| setting_of(d, key, rule))
        .map(|v| (Level::Product, v));
    resolve(rule, [country, institution, product].into_iter().flatten())
}

/// A value of a draft that is less strict than a higher level, with both values.
pub struct Broken {
    /// Place of the value.
    pub place: (String, String, String),
    /// The value of the draft.
    pub value: Setting,
    /// The value that holds above it.
    pub bound: Setting,
}

/// Unknown keys, values out of range and values less strict than a higher level.
#[must_use]
pub fn bounds(day: &str, pack: &Pack, all: &Documents, found: &mut Vec<Finding>) -> Vec<Broken> {
    let mut broken = Vec::new();
    for ((kind, name), document) in all {
        let Some(values) = document.get("values").and_then(Value::as_object) else {
            continue;
        };
        for (key, raw) in values {
            let path = format!("values.{key}");
            let Some((rule, _)) = rule(key) else {
                fail(found, "unknown_key", kind, name, &path);
                continue;
            };
            let Some(value) = Setting::read(rule, raw) else {
                fail(found, "out_of_range", kind, name, &path);
                continue;
            };
            let stated = raw.as_str().unwrap_or_default();
            if settings::known(key) && !settings::may_be(key, kind, stated) {
                fail(found, "out_of_range", kind, name, &path);
                continue;
            }
            // The higher level of a product is the institution within the pack.
            let above = if kind == "products" {
                effective(key, None, day, pack, all).map(|e| e.value)
            } else {
                pack.on(key, day).map(|v| v.value.clone())
            };
            if let Some(bound) = above.filter(|bound| !value.keeps(rule, bound)) {
                fail(found, "bound", kind, name, &path);
                let place = (kind.clone(), name.clone(), path);
                broken.push(Broken {
                    place,
                    value,
                    bound,
                });
            }
            if pack.on(key, day).is_some_and(|v| !v.verified) {
                let place = format!("{kind}.{name}.values.{key}");
                found.push(Finding {
                    code: "unverified",
                    failed: false,
                    place,
                });
            }
        }
    }
    broken
}

/// References to documents and features that the set does not contain (CFG-035).
pub fn references(all: &Documents, found: &mut Vec<Finding>) {
    for ((kind, name), document) in all {
        let refs = document.get("refs").and_then(Value::as_array);
        for (place, one) in refs.into_iter().flatten().enumerate() {
            let text = |m| one.get(m).and_then(Value::as_str).unwrap_or("").to_owned();
            if !all.contains_key(&(text("kind"), text("name"))) {
                fail(found, "reference", kind, name, &format!("refs.{place}"));
            }
        }
        if kind == "products" {
            product_references(name, document, all, found);
        }
    }
}

/// The documents of prices and the movement types that a product names.
fn product_references(name: &str, product: &Value, all: &Documents, found: &mut Vec<Finding>) {
    for kind in ["limits", "fees"] {
        let named = product.get(kind).and_then(Value::as_str);
        if named.is_some_and(|n| !all.contains_key(&(kind.to_owned(), n.to_owned()))) {
            fail(found, "reference", "products", name, kind);
        }
    }
    let types = product.get("movementTypes").and_then(Value::as_array);
    for (place, one) in types.into_iter().flatten().enumerate() {
        if one
            .as_str()
            .and_then(movement::definitions::definition)
            .is_none()
        {
            let path = format!("movementTypes.{place}");
            fail(found, "reference", "products", name, &path);
        }
    }
}

/// Features that are on while a feature they need is off or unknown, or that the pack forbids.
pub fn contradictions(day: &str, pack: &Pack, all: &Documents, found: &mut Vec<Finding>) {
    let features: BTreeMap<&String, (&String, &Value)> = all
        .iter()
        .filter(|((kind, _), _)| kind == "features")
        .filter_map(|((_, name), d)| Some((name, d.get("features")?.as_object()?)))
        .flat_map(|(name, members)| members.iter().map(move |(f, v)| (f, (name, v))))
        .collect();
    let on = |f: &Value| f.get("on").and_then(Value::as_bool) == Some(true);
    let forbidden = match pack.on("services.forbidden", day).map(|v| &v.value) {
        Some(Setting::List(list)) => list.clone(),
        _ => BTreeSet::new(),
    };
    for (feature, (name, value)) in features.iter().filter(|(_, (_, v))| on(v)) {
        if forbidden.contains(feature.as_str()) {
            fail(found, "forbidden_service", "features", name, feature);
        }
        let needs = value.get("requires").and_then(Value::as_array);
        for need in needs.into_iter().flatten().filter_map(Value::as_str) {
            if !features.get(&need.to_owned()).is_some_and(|(_, v)| on(v)) {
                fail(found, "dependency", "features", name, feature);
            }
        }
    }
}

/// Whether the institution serves the place of a person, outlet or company (CFG-064). A place
/// that it does not list is not served, and without a list none is.
#[must_use]
pub fn served(documents: &Documents, place: &str) -> bool {
    let listed = institution(documents).and_then(|d| d.get("places")?.as_array());
    listed.is_some_and(|all| all.iter().any(|p| p.as_str() == Some(place)))
}

/// Listed places without a confirmed pack, and channels and levels that the pack does not
/// allow (CFG-064, 065). This program holds the pack of the home country only.
pub fn places_and_levels(day: &str, pack: &Pack, all: &Documents, found: &mut Vec<Finding>) {
    let regions: BTreeSet<&str> = pack.regions().collect();
    let listed = institution(all).and_then(|d| d.get("places")?.as_array());
    for place in listed.into_iter().flatten().filter_map(Value::as_str) {
        if place != pack.country && !regions.contains(place) {
            fail(found, "place_unconfirmed", "institution", "default", place);
        }
    }
    let ussd_forbidden = pack
        .on("ussd.channelAllowed", day)
        .is_some_and(|v| v.value == Setting::Flag(false));
    let used = match pack.on("levels.used", day).map(|v| &v.value) {
        Some(Setting::List(list)) => Some(list),
        _ => None,
    };
    for ((kind, name), document) in all {
        let on = |f: &str| {
            let feature = document.get("features").and_then(|d| d.get(f));
            feature.and_then(|v| v.get("on")?.as_bool()) == Some(true)
        };
        if kind == "features" && ussd_forbidden && on("ussd") {
            fail(found, "forbidden_channel", kind, name, "ussd");
        }
        let levels = document.get("levels").and_then(Value::as_array);
        for level in levels.into_iter().flatten().filter(|_| kind == "products") {
            let level = level
                .as_str()
                .map_or_else(|| level.to_string(), str::to_owned);
            if used.is_some_and(|used| !used.contains(&level)) {
                fail(found, "level_not_used", kind, name, "levels");
            }
        }
    }
}

/// Every switch has an owner and a day for its removal, unless it is a setting of the
/// institution (CFG-070, QLT-055); fonts come from the delivered list (CFG-080).
pub fn owners_and_fonts(all: &Documents, found: &mut Vec<Finding>) {
    for ((kind, name), document) in all {
        let features = document.get("features").and_then(Value::as_object);
        for (feature, value) in features
            .into_iter()
            .flatten()
            .filter(|_| kind == "features")
        {
            let setting = value.get("setting").and_then(Value::as_bool) == Some(true);
            if value.get("owner").is_none() || (!setting && value.get("removeBy").is_none()) {
                fail(found, "owner", kind, name, feature);
            }
        }
        if kind == "brand" && !crate::brand::foreign_fonts(document).is_empty() {
            fail(found, "font", kind, name, "fonts");
        }
    }
}

/// Every text map of a document, with its path.
fn texts<'a>(kind: &str, document: &'a Value) -> Vec<(String, &'a Value)> {
    let mut found: Vec<(String, &Value)> = Vec::new();
    if matches!(kind, "brand" | "products") {
        found.extend(document.get("names").map(|v| ("names".to_owned(), v)));
    }
    if kind == "calendar" {
        let days = document.get("holidays").and_then(Value::as_array);
        for (place, day) in days.into_iter().flatten().enumerate() {
            found.extend(
                day.get("name")
                    .map(|v| (format!("holidays.{place}.name"), v)),
            );
        }
    }
    found
}

/// Texts that lack a language of the institution. Without the languages nothing can be checked,
/// so every text is then a finding.
pub fn translations(all: &Documents, found: &mut Vec<Finding>) {
    let languages: Vec<&str> = institution(all)
        .and_then(|d| d.get("languages")?.as_array())
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    for ((kind, name), document) in all {
        for (path, map) in texts(kind, document) {
            if languages.is_empty() {
                fail(found, "translation", kind, name, &path);
            }
            for language in &languages {
                if map.get(*language).is_none() {
                    fail(
                        found,
                        "translation",
                        kind,
                        name,
                        &format!("{path}.{language}"),
                    );
                }
            }
        }
    }
}

/// Colour pairs of a brand that are too faint (CFG-033).
pub fn contrast(all: &Documents, found: &mut Vec<Finding>) {
    for ((kind, name), document) in all.iter().filter(|((kind, _), _)| kind == "brand") {
        for theme in ["light", "dark"] {
            let pairs = document.get(theme).and_then(Value::as_array);
            for (place, pair) in pairs.into_iter().flatten().enumerate() {
                if too_faint(pair) {
                    fail(found, "contrast", kind, name, &format!("{theme}.{place}"));
                }
            }
        }
    }
}

/// Every value of the pack and of the documents that no program reads: it changes nothing, and
/// the check says so (CFG-114).
#[must_use]
pub fn without_effect(day: &str, pack: &Pack, all: &Documents) -> Vec<String> {
    let stated = |key: &str| {
        let of = |document: &Value| document.get("values").is_some_and(|v| v.get(key).is_some());
        pack.on(key, day).is_some() || all.values().any(of)
    };
    let levels = |key: &'static str| {
        let each = key.contains("<n>");
        let names = (0..4).map(move |n| key.replace("<n>", &n.to_string()));
        names.take(if each { 4 } else { 1 })
    };
    let idle = settings::idle().flat_map(levels);
    idle.filter(|key| stated(key)).collect()
}

/// All checks of a set of documents, as it would be in force.
#[must_use]
pub fn all_of(day: &str, pack: &Pack, all: &Documents) -> (Vec<Finding>, Vec<Broken>) {
    let mut found = Vec::new();
    for ((kind, name), document) in all {
        shape(kind, name, document, &mut found);
    }
    let broken = bounds(day, pack, all, &mut found);
    references(all, &mut found);
    contradictions(day, pack, all, &mut found);
    places_and_levels(day, pack, all, &mut found);
    translations(all, &mut found);
    contrast(all, &mut found);
    owners_and_fonts(all, &mut found);
    for key in without_effect(day, pack, all) {
        found.push(Finding {
            code: "without_effect",
            failed: false,
            place: format!("values.{key}"),
        });
    }
    found.sort();
    found.dedup();
    (found, broken)
}

/// In `live` no country value counts that nobody has confirmed (CFG-034): each is listed.
pub fn live(day: &str, pack: &Pack, found: &mut Vec<Finding>) {
    for finding in found.iter_mut().filter(|f| f.code == "unverified") {
        finding.failed = true;
    }
    for key in pack.unverified(day) {
        let place = format!("pack.{key}");
        found.push(Finding {
            code: "unverified",
            failed: true,
            place,
        });
    }
}

/// Members of a release whose owner offers a trial and has handed in none for this content
/// (CFG-031).
pub fn untried(members: &[(String, String)], found: &mut Vec<Finding>) {
    const TRIED: &[&str] = &["limits", "fees", "commission", "rates", "risk_rules"];
    for (kind, name) in members {
        if TRIED.contains(&kind.as_str()) {
            fail(found, "trial_missing", kind, name, "trial");
        }
    }
}

/// What stops a stored snapshot from being used. A bound that a newer pack has moved does not:
/// the stricter value applies instead (CFG-023).
#[must_use]
pub fn unusable(all: &Documents) -> Option<Finding> {
    let mut found = Vec::new();
    for ((kind, name), document) in all {
        shape(kind, name, document, &mut found);
        let values = document.get("values").and_then(Value::as_object);
        for (key, raw) in values.into_iter().flatten() {
            if rule(key).and_then(|(r, _)| Setting::read(r, raw)).is_none() {
                fail(
                    &mut found,
                    "unknown_key",
                    kind,
                    name,
                    &format!("values.{key}"),
                );
            }
        }
    }
    references(all, &mut found);
    found.into_iter().next()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Documents, references};

    fn places(all: &Documents) -> Vec<String> {
        let mut found = Vec::new();
        references(all, &mut found);
        found.into_iter().map(|f| f.place).collect()
    }

    // Verifies: CFG-035.
    #[test]
    fn a_product_names_only_what_exists() {
        let product = json!({
            "code": "a", "limits": "low", "fees": "std",
            "movementTypes": ["p2p_transfer", "no_such_type"],
        });
        let mut all = Documents::from([(("products".into(), "a".into()), product)]);
        assert_eq!(places(&all).len(), 3);
        all.insert(("limits".into(), "low".into()), json!({}));
        // A document of another kind does not stand in for the one that is named.
        all.insert(("limits".into(), "std".into()), json!({}));
        assert_eq!(places(&all).len(), 2);
        all.insert(("fees".into(), "std".into()), json!({}));
        assert_eq!(places(&all), ["products.a.movementTypes.1"]);
    }
}
