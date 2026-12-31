// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the institution decides in documents for `agents` and `merchants`: the classes of
//! agents and the categories of trade. One fault refuses the whole document, and the release
//! before it stays in force; without a document nobody is taken on.

use std::collections::BTreeSet;

use agents::{AgentPayoutRhythm, Class, Kind, Narrowing, Supervision};
use kit_ids::Instant;
use kit_program::run::StartFault;
use merchants::{Category, RiskValues};
use serde_json::Value;
use standing::Release;

/// The one document of a kind; nothing where there is none.
fn only<'a>(release: &'a Release, kind: &'static str) -> Result<Option<&'a Value>, StartFault> {
    let mut found = release.documents(kind).map(|(_, document)| document);
    match (found.next(), found.next()) {
        (document, None) => Ok(document),
        _ => Err(StartFault::Serve(kind)),
    }
}

fn word(value: &Value, name: &str) -> Option<String> {
    let text = value.get(name)?.as_str()?;
    (!text.is_empty()).then(|| text.to_owned())
}

fn count(value: &Value, name: &str) -> Option<u32> {
    value.get(name)?.as_u64()?.try_into().ok()
}

/// Every entry of a list; nothing if one of them is wrong. A list that is missing is empty.
fn each<T>(value: &Value, name: &str, read: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    match value.get(name) {
        None => Some(Vec::new()),
        Some(list) => list.as_array()?.iter().map(read).collect(),
    }
}

fn distinct<'a>(mut codes: impl Iterator<Item = &'a String>) -> bool {
    let mut seen = BTreeSet::new();
    codes.all(|code| seen.insert(code))
}

/// The document `agent_classes`.
#[derive(Clone, Default)]
pub(crate) struct AgentClasses {
    pub(crate) contract_version: String,
    pub(crate) classes: Vec<Class>,
    pub(crate) narrowings: Vec<Narrowing>,
    pub(crate) supervision: Option<Supervision>,
}

fn service(value: &Value) -> Option<Kind> {
    let word = value.as_str()?;
    Kind::ALL.iter().copied().find(|kind| kind.code() == word)
}

fn corner(value: &Value) -> Option<(i64, i64)> {
    let part = |name, most: u64| {
        let part = value.get(name)?.as_i64()?;
        (part.unsigned_abs() <= most).then_some(part)
    };
    Some((
        part("latitude", 900_000_000)?,
        part("longitude", 1_800_000_000)?,
    ))
}

fn class(value: &Value) -> Option<Class> {
    let payout = word(value, "payout")?;
    let mut rhythms = AgentPayoutRhythm::ALL.iter().copied();
    let found = Class {
        code: word(value, "code")?,
        services: each(value, "services", service)?,
        checks: each(value, "checks", |check| check.as_str().map(str::to_owned))?,
        deposit_minor: match value.get("depositMinor") {
            None => None,
            Some(deposit) => Some(deposit.as_i64().filter(|deposit| *deposit > 0)?),
        },
        area: match value.get("area") {
            None => None,
            Some(_) => Some(each(value, "area", corner)?).filter(|area| area.len() >= 3),
        },
        payout: rhythms.find(|rhythm| rhythm.code() == payout)?,
        max_outlets: count(value, "maxOutlets")?,
        max_assistants: count(value, "maxAssistants")?,
    };
    // A class without a check would approve anybody (`AGT-003`), and an area of two corners
    // would allow every place.
    let bounded = found.area.is_some() == value.get("area").is_some();
    (bounded && !found.checks.is_empty() && !found.services.is_empty()).then_some(found)
}

fn supervision(value: &Value) -> Option<Supervision> {
    Some(Supervision {
        inactive_days: count(value, "inactiveDays")?,
        failed_code_percent: count(value, "failedCodePercent")?,
        failed_code_minimum: count(value, "failedCodeMinimum")?,
        complaints: count(value, "complaints")?,
        distance_refusals: count(value, "distanceRefusals")?,
        outside_hours: count(value, "outsideHours")?,
        round_trips: count(value, "roundTrips")?,
    })
}

fn agents_of(document: &Value) -> Option<AgentClasses> {
    let found = AgentClasses {
        contract_version: word(document, "contractVersion")?,
        classes: each(document, "classes", class)?,
        narrowings: each(document, "narrowings", |value| {
            Some(Narrowing {
                class_code: word(value, "class")?,
                services: each(value, "services", service)?,
                from: Instant::parse(value.get("from")?.as_str()?).ok()?,
            })
        })?,
        supervision: match document.get("supervision") {
            None => None,
            Some(value) => Some(supervision(value)?),
        },
    };
    let known = |narrowing: &Narrowing| {
        let mut classes = found.classes.iter();
        classes.any(|class| class.code == narrowing.class_code)
    };
    let sound = distinct(found.classes.iter().map(|class| &class.code))
        && found.narrowings.iter().all(known);
    sound.then_some(found)
}

pub(crate) fn agent_classes(release: &Release) -> Result<AgentClasses, StartFault> {
    let kind = "agent_classes";
    only(release, kind)?.map_or_else(
        || Ok(AgentClasses::default()),
        |document| agents_of(document).ok_or(StartFault::Serve(kind)),
    )
}

/// The document `merchant_categories`.
#[derive(Clone, Default)]
pub(crate) struct Trade {
    pub(crate) contract_version: String,
    /// Those that may be sold under; a forbidden one is left out, as one that is not listed.
    pub(crate) categories: Vec<Category>,
    pub(crate) reserved_names: Vec<String>,
    pub(crate) risk: Option<RiskValues>,
}

fn risk(value: &Value) -> Option<RiskValues> {
    let floor = |name| value.get(name)?.as_i64().filter(|floor| *floor >= 0);
    Some(RiskValues {
        growth_floor: floor("growthFloorMinor")?,
        growth_times: count(value, "growthTimes").filter(|times| *times > 0)?,
        refund_floor: floor("refundFloorMinor")?,
        refund_share_ppm: count(value, "refundSharePpm").filter(|share| *share <= 1_000_000)?,
    })
}

fn trade_of(document: &Value) -> Option<Trade> {
    let listed = each(document, "categories", |value| {
        let class = word(value, "class")?;
        let papers = value
            .get("papers")
            .map_or(Some(0), |_| count(value, "papers"))?;
        let code = word(value, "code")?;
        let four = code.len() == 4 && code.bytes().all(|digit| digit.is_ascii_digit());
        // A restricted one names the evidence that a decision needs (`MER-004`).
        let sound = match &*class {
            "allowed" | "forbidden" => papers == 0,
            "restricted" => papers > 0,
            _ => false,
        };
        (four && sound).then_some((class, code, papers))
    })?;
    if !distinct(listed.iter().map(|(_, code, _)| code)) {
        return None;
    }
    let mut categories = Vec::new();
    for (class, code, papers) in listed {
        if class != "forbidden" {
            categories.push(Category {
                code,
                restricted: class == "restricted",
                papers,
            });
        }
    }
    Some(Trade {
        contract_version: word(document, "contractVersion")?,
        categories,
        reserved_names: each(document, "reservedNames", |name| {
            name.as_str().map(str::to_owned)
        })?,
        risk: match document.get("risk") {
            None => None,
            Some(value) => Some(risk(value)?),
        },
    })
}

pub(crate) fn trade(release: &Release) -> Result<Trade, StartFault> {
    let kind = "merchant_categories";
    only(release, kind)?.map_or_else(
        || Ok(Trade::default()),
        |document| trade_of(document).ok_or(StartFault::Serve(kind)),
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use serde_json::json;

    use super::*;

    fn classes() -> Value {
        json!({"contractVersion": "2027-1",
            "classes": [{"code": "shop", "services": ["cash_in", "cash_out"],
                "checks": ["licence"], "depositMinor": 500_000, "payout": "daily",
                "maxOutlets": 3, "maxAssistants": 5,
                "area": [{"latitude": 1, "longitude": 1}, {"latitude": 2, "longitude": 1},
                    {"latitude": 1, "longitude": 2}]}],
            "narrowings": [{"class": "shop", "services": ["cash_out"],
                "from": "2027-06-01T00:00:00.000Z"}],
            "supervision": {"inactiveDays": 30, "failedCodePercent": 20, "failedCodeMinimum": 5,
                "complaints": 3, "distanceRefusals": 5, "outsideHours": 9, "roundTrips": 4}})
    }

    // Verifies: AGT-003, AGT-110, CFG-001.
    #[test]
    fn a_class_without_a_check_or_with_a_loose_area_refuses_the_document() {
        let read = agents_of(&classes()).unwrap();
        assert_eq!(read.classes[0].services, [Kind::CashIn, Kind::CashOut]);
        assert_eq!(read.classes[0].deposit_minor, Some(500_000));
        assert_eq!(read.supervision.unwrap().inactive_days, 30);
        let faults = [
            ("/classes/0/checks", json!([])),
            ("/classes/0/services", json!(["cash_in", "loans"])),
            ("/classes/0/area", json!([{"latitude": 1, "longitude": 1}])),
            ("/classes/0/area/0/latitude", json!(900_000_001)),
            ("/classes/0/depositMinor", json!(0)),
            ("/classes/0/payout", json!("weekly")),
            ("/narrowings/0/class", json!("kiosk")),
            ("/narrowings/0/from", json!("June")),
            ("/supervision/complaints", json!(-1)),
            ("/contractVersion", json!("")),
        ];
        for (place, wrong) in faults {
            let mut document = classes();
            *document.pointer_mut(place).unwrap() = wrong;
            assert!(agents_of(&document).is_none(), "{place}");
        }
        let mut twice = classes();
        let first = twice["classes"][0].clone();
        twice["classes"].as_array_mut().unwrap().push(first);
        assert!(agents_of(&twice).is_none());
    }

    fn categories() -> Value {
        json!({"contractVersion": "2027-1", "reservedNames": ["Central Bank"],
            "categories": [{"code": "5411", "class": "allowed"},
                {"code": "5912", "class": "restricted", "papers": 2},
                {"code": "7995", "class": "forbidden"}],
            "risk": {"growthFloorMinor": 1_000_000, "growthTimes": 5,
                "refundFloorMinor": 100_000, "refundSharePpm": 200_000}})
    }

    // Verifies: MER-004, MER-083, CFG-001.
    #[test]
    fn a_forbidden_category_is_as_one_that_is_not_listed() {
        let read = trade_of(&categories()).unwrap();
        let codes: Vec<_> = read.categories.iter().map(|one| &*one.code).collect();
        assert_eq!(codes, ["5411", "5912"]);
        assert!(!read.categories[0].restricted && read.categories[1].restricted);
        let faults = [
            ("/categories/0/code", json!("541")),
            ("/categories/0/code", json!("7995")),
            ("/categories/0/class", json!("maybe")),
            ("/categories/1/papers", json!(0)),
            ("/risk/growthTimes", json!(0)),
            ("/risk/refundSharePpm", json!(1_000_001)),
            ("/risk/refundFloorMinor", json!(-1)),
        ];
        for (place, wrong) in faults {
            let mut document = categories();
            *document.pointer_mut(place).unwrap() = wrong;
            assert!(trade_of(&document).is_none(), "{place}");
        }
    }
}
