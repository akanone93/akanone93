// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the institution decides in documents for `agents`, `merchants`, `savings`, `cards` and
//! `messages`: classes of agents, categories of trade, products, rules and approved texts. One
//! fault refuses the whole document. The programs of the modules read a release with these
//! functions, and `configuration` tries the same ones before it lets a release start: what one
//! accepts, the other can use. Without a document nobody is taken on and nothing is offered.

mod billers;
mod help;
mod loans;
mod queues;
mod reports;

use std::collections::BTreeSet;

use ::agents::{AgentPayoutRhythm, Class, Kind, Narrowing, Supervision};
use ::cards::ports::Product;
use ::merchants::{Category, RiskValues};
use ::savings::{DayCount, ProductTerms, Protection, Tier};
use configuration::checks::Documents;
use configuration::{retention, terms};
use jiff::civil::Date;
use kit_ids::Instant;
use kit_money::{Currency, Money};
use kit_program::part::hex;
use kit_program::run::StartFault;
use messages::RuleBook;
use reach::texts::Approved;
use serde_json::Value;

pub use billers::{billers, languages};
pub use help::help;
pub use loans::{Loans, loans};
pub use queues::{Checklist, checklists};
pub use reports::{DueRule, Plan, plans, reports};

/// The value of a code that the interface knows.
macro_rules! known {
    ($value:expr, $name:literal, $code:ty) => {{
        let word = $value.get($name)?.as_str()?;
        <$code>::ALL
            .iter()
            .copied()
            .find(|one| one.code() == word)?
    }};
}

pub(crate) use known;

/// The documents of a kind, with their names.
fn documents<'a>(all: &'a Documents, kind: &'a str) -> impl Iterator<Item = (&'a str, &'a Value)> {
    let of = all.iter().filter(move |((of, _), _)| of == kind);
    of.map(|((_, name), document)| (name.as_str(), document))
}

/// The one document of a kind; nothing where there is none.
fn only<'a>(all: &'a Documents, kind: &'static str) -> Result<Option<&'a Value>, StartFault> {
    let mut found = documents(all, kind).map(|(_, document)| document);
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
pub struct AgentClasses {
    /// The version of the contract that is signed.
    pub contract_version: String,
    /// The classes.
    pub classes: Vec<Class>,
    /// What some places allow less of.
    pub narrowings: Vec<Narrowing>,
    /// How agents are looked after.
    pub supervision: Option<Supervision>,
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

/// Reads the document `agent_classes`.
///
/// # Errors
///
/// [`StartFault::Serve`] with the kind if a document cannot be used.
pub fn agent_classes(all: &Documents) -> Result<AgentClasses, StartFault> {
    let kind = "agent_classes";
    only(all, kind)?.map_or_else(
        || Ok(AgentClasses::default()),
        |document| agents_of(document).ok_or(StartFault::Serve(kind)),
    )
}

/// The document `merchant_categories`.
#[derive(Clone, Default)]
pub struct Trade {
    /// The version of the contract that is signed.
    pub contract_version: String,
    /// Those that may be sold under; a forbidden one is left out, as one that is not listed.
    /// The categories of trade.
    pub categories: Vec<Category>,
    /// Names that no merchant may bear.
    pub reserved_names: Vec<String>,
    /// The thresholds of the risk of a merchant.
    pub risk: Option<RiskValues>,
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

/// Reads the document `merchant_categories`.
///
/// # Errors
///
/// [`StartFault::Serve`] with the kind if a document cannot be used.
pub fn trade(all: &Documents) -> Result<Trade, StartFault> {
    let kind = "merchant_categories";
    only(all, kind)?.map_or_else(
        || Ok(Trade::default()),
        |document| trade_of(document).ok_or(StartFault::Serve(kind)),
    )
}

/// Every document of a kind, its name being the code of the product.
fn products<T>(
    all: &Documents,
    kind: &'static str,
    read: impl Fn(&str, &Value) -> Option<T>,
) -> Result<Vec<T>, StartFault> {
    let all = documents(all, kind).map(|(name, value)| read(name, value));
    all.collect::<Option<_>>().ok_or(StartFault::Serve(kind))
}

fn flag(value: &Value, name: &str) -> Option<bool> {
    value.get(name)?.as_bool()
}

fn ppm(value: &Value, name: &str) -> Option<i32> {
    let part = value.get(name)?.as_i64()?;
    let part = i32::try_from(part).ok()?;
    (0..=1_000_000).contains(&part).then_some(part)
}

fn amount(value: &Value, name: &str) -> Option<i64> {
    value.get(name)?.as_i64().filter(|amount| *amount >= 0)
}

/// A member that may be missing; nothing if it is there and wrong.
#[expect(
    clippy::option_option,
    reason = "the outer one is the fault, the inner one the member"
)]
fn maybe<T>(
    value: &Value,
    name: &str,
    read: impl Fn(&Value, &str) -> Option<T>,
) -> Option<Option<T>> {
    match value.get(name) {
        None => Some(None),
        Some(_) => read(value, name).map(Some),
    }
}

fn day(value: &Value, name: &str) -> Option<Date> {
    value.get(name)?.as_str()?.parse().ok()
}

fn tier(value: &Value) -> Option<Tier> {
    Some(Tier {
        code: word(value, "code")?,
        from: amount(value, "fromMinor")?,
        to: maybe(value, "toMinor", amount)?,
        rate_ppm: ppm(value, "ratePpm")?,
    })
}

fn terms_of(product: &str, value: &Value) -> Option<ProductTerms> {
    let currency = Currency::parse(&word(value, "currencyCode")?).ok()?;
    let term = |days: &Value| u32::try_from(days.as_u64()?).ok().filter(|days| *days > 0);
    let found = ProductTerms {
        product: product.to_owned(),
        version: count(value, "version").filter(|version| *version > 0)?,
        from: day(value, "from")?,
        until: maybe(value, "until", day)?,
        currency,
        day_count: match value.get("dayCount")?.as_str()? {
            "actual_365" => DayCount::Actual365,
            "actual_360" => DayCount::Actual360,
            "actual_actual" => DayCount::ActualActual,
            _ => return None,
        },
        tiers: each(value, "tiers", tier)?,
        tax_ppm: ppm(value, "taxPpm")?,
        islamic: flag(value, "islamic")?,
        minimum: amount(value, "minimumMinor")?,
        maximum: amount(value, "maximumMinor")?,
        term_days: each(value, "termDays", term)?,
        early_rate_ppm: ppm(value, "earlyRatePpm")?,
        partial_allowed: flag(value, "partialAllowed")?,
        protection: match value.get("protection") {
            None => None,
            Some(value) => Some(Protection {
                text_code: word(value, "textCode")?,
                limit: maybe(value, "limitMinor", amount)?.map(|limit| Money::new(currency, limit)),
            }),
        },
    };
    let lasts = found.until.is_none_or(|until| until > found.from);
    (lasts && found.is_valid()).then_some(found)
}

/// The versions of one product of `savings`, their numbers and first days rising.
fn versions(product: &str, document: &Value) -> Option<Vec<ProductTerms>> {
    let all = each(document, "versions", |value| terms_of(product, value))?;
    let rising = all.is_sorted_by(|one, next| one.version < next.version && one.from <= next.from);
    (rising && !all.is_empty()).then_some(all)
}

/// The documents `savings_products`.
///
/// # Errors
///
/// [`StartFault::Serve`] with the kind if a document cannot be used.
pub fn savings_terms(all: &Documents) -> Result<Vec<ProductTerms>, StartFault> {
    products(all, "savings_products", versions).map(|all| all.concat())
}

fn card_of(code: &str, value: &Value) -> Option<Product> {
    let known = |all: &[&str], word: &str| all.contains(&word);
    let form = |form: &Value| {
        let form = form.as_str()?;
        known(&["physical", "virtual", "single_use"], form).then(|| form.to_owned())
    };
    let four = |code: &Value| {
        let code = code.as_str()?;
        let four = code.len() == 4 && code.bytes().all(|digit| digit.is_ascii_digit());
        four.then(|| code.to_owned())
    };
    let on = value.get("switches")?;
    let most = value.get("maximum")?;
    let fee = match value.get("fee") {
        None => None,
        Some(fee) => {
            let currency = Currency::parse(&word(fee, "currencyCode")?).ok()?;
            Some(Money::new(currency, amount(fee, "minor")?))
        }
    };
    let found = Product {
        code: code.to_owned(),
        kind: word(value, "kind").filter(|kind| known(&["debit", "wallet", "credit"], kind))?,
        forms: each(value, "forms", form)?,
        min_level: count(value, "minLevel")?
            .try_into()
            .ok()
            .filter(|l| *l <= 3)?,
        fee,
        maximum: [
            maybe(most, "paymentMinor", amount)?,
            maybe(most, "dayMinor", amount)?,
            maybe(most, "monthMinor", amount)?,
        ],
        switches: [
            flag(on, "online")?,
            flag(on, "abroad")?,
            flag(on, "contactless")?,
            flag(on, "cashMachine")?,
            flag(on, "magneticStripe")?,
        ],
        blocked_categories: each(value, "blockedCategories", four)?,
        renews: flag(value, "renews")?,
    };
    (!found.forms.is_empty()).then_some(found)
}

/// The documents `card_products`.
///
/// # Errors
///
/// [`StartFault::Serve`] with the kind if a document cannot be used.
pub fn cards(all: &Documents) -> Result<Vec<Product>, StartFault> {
    products(all, "card_products", card_of)
}

/// The document `message_rules`.
///
/// # Errors
///
/// [`StartFault::Serve`] with the kind if a document cannot be used.
pub fn rules(all: &Documents) -> Result<RuleBook, StartFault> {
    const KIND: &str = "message_rules";
    let read = |one| RuleBook::read(one).map_err(|_| StartFault::Serve(KIND));
    only(all, KIND)?.map_or_else(|| Ok(RuleBook::default()), read)
}

/// The plugin whose texts are the messages.
const PLUGIN: &str = "inbox";

fn entry(entry: &Value) -> Option<Approved> {
    let language = |one: &Value| one.as_str().map(str::to_owned);
    Some(Approved {
        release: entry.get("release")?.as_str()?.to_owned(),
        pack_digest: hex(entry.get("textPack")?.as_str()?)?.try_into().ok()?,
        languages: entry
            .get("languages")?
            .as_array()?
            .iter()
            .map(language)
            .collect::<Option<_>>()?,
    })
}

/// The releases of the messages that the institution has approved, the oldest first.
///
/// # Errors
///
/// [`StartFault::Serve`] with the kind if the document cannot be used.
pub fn approved(all: &Documents) -> Result<Vec<Approved>, StartFault> {
    const KIND: &str = "releases";
    let Some((_, document)) = documents(all, KIND).find(|(name, _)| *name == PLUGIN) else {
        return Ok(Vec::new());
    };
    let list = document.get("approved").and_then(Value::as_array);
    let list = list.and_then(|list| list.iter().map(entry).collect());
    list.ok_or(StartFault::Serve(KIND))
}

/// The kinds whose module could not use these documents.
#[must_use]
pub fn unusable(all: &Documents) -> Vec<&'static str> {
    let tried = [
        ("agent_classes", agent_classes(all).is_ok()),
        ("merchant_categories", trade(all).is_ok()),
        ("savings_products", savings_terms(all).is_ok()),
        ("card_products", cards(all).is_ok()),
        ("billers", billers(all).is_ok()),
        ("loan_products", loans(all).is_ok()),
        ("message_rules", rules(all).is_ok()),
        ("releases", approved(all).is_ok()),
        (terms::KIND, terms::Terms::of(all).is_some()),
        ("reports", reports(all).is_ok() && plans(all).is_ok()),
        ("help", help(all).is_ok()),
        ("staff_queues", checklists(all).is_ok()),
        // The program `people` compares the periods with the law of the country pack.
        (retention::KIND, retention::rules(all, |_| None).is_some()),
        (
            "connectors",
            documents(all, "connectors").all(|(name, one)| connectors::usable(one, name)),
        ),
    ];
    let wrong = tried.into_iter().filter(|(_, usable)| !usable);
    wrong.map(|(kind, _)| kind).collect()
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

    // Verifies: SAV-020, CFG-001.
    #[test]
    fn terms_with_a_gap_a_wrong_rate_or_a_falling_version_are_refused() {
        let version = |number: u32, from: &str| {
            json!({"version": number, "from": from, "currencyCode": "ETB",
                "dayCount": "actual_365", "taxPpm": 50_000, "islamic": false,
                "minimumMinor": 100, "maximumMinor": 1_000_000, "termDays": [90, 180],
                "earlyRatePpm": 0, "partialAllowed": false,
                "protection": {"textCode": "deposit_fund", "limitMinor": 10_000_000},
                "tiers": [{"code": "a", "fromMinor": 0, "toMinor": 1000, "ratePpm": 10_000},
                    {"code": "b", "fromMinor": 1000, "ratePpm": 20_000}]})
        };
        let document = || json!({"versions": [version(1, "2027-01-01"), version(2, "2027-07-01")]});
        let read = versions("term", &document()).unwrap();
        assert_eq!((read.len(), &*read[1].product), (2, "term"));
        assert_eq!(read[0].tiers[1].to, None);
        let faults = [
            ("/versions/0/tiers/1/fromMinor", json!(1001)),
            ("/versions/0/tiers/0/ratePpm", json!(1_000_001)),
            ("/versions/0/taxPpm", json!(-1)),
            ("/versions/0/termDays", json!([0])),
            ("/versions/0/minimumMinor", json!(0)),
            ("/versions/0/currencyCode", json!("birr")),
            ("/versions/0/from", json!("2027-13-01")),
            ("/versions/1/version", json!(1)),
            ("/versions/1/from", json!("2026-01-01")),
            ("/versions/0/protection/limitMinor", json!("much")),
            ("/versions", json!([])),
        ];
        for (place, wrong) in faults {
            let mut document = document();
            *document.pointer_mut(place).unwrap() = wrong;
            assert!(versions("term", &document).is_none(), "{place}");
        }
    }

    // Verifies: CRD-001, CFG-001.
    #[test]
    fn a_card_with_a_wrong_maximum_or_without_a_switch_is_no_product() {
        let card = || {
            json!({"kind": "wallet", "forms": ["virtual"], "minLevel": 2, "renews": true,
                "fee": {"currencyCode": "ETB", "minor": 5000},
                "maximum": {"paymentMinor": 100_000, "dayMinor": 300_000},
                "switches": {"online": true, "abroad": false, "contactless": true,
                    "cashMachine": true, "magneticStripe": false},
                "blockedCategories": ["7995"]})
        };
        let read = card_of("basic", &card()).unwrap();
        assert_eq!(read.maximum, [Some(100_000), Some(300_000), None]);
        assert_eq!(read.switches, [true, false, true, true, false]);
        let faults = [
            ("/kind", json!("gift")),
            ("/forms", json!([])),
            ("/forms/0", json!("paper")),
            ("/minLevel", json!(4)),
            ("/maximum/dayMinor", json!(null)),
            ("/maximum/paymentMinor", json!(-1)),
            ("/switches/abroad", json!("no")),
            ("/blockedCategories/0", json!("casino")),
            ("/fee/minor", json!(-1)),
        ];
        for (place, wrong) in faults {
            let mut document = card();
            *document.pointer_mut(place).unwrap() = wrong;
            assert!(card_of("basic", &document).is_none(), "{place}");
        }
    }

    // Verifies: CFG-001, CFG-040.
    #[test]
    fn each_kind_that_its_module_cannot_use_is_named_and_an_empty_release_is_usable() {
        assert_eq!(unusable(&Documents::new()), [""; 0]);
        let kinds = [
            ("agent_classes", "a"),
            ("merchant_categories", "a"),
            ("savings_products", "a"),
            ("card_products", "a"),
            ("billers", "a"),
            ("loan_products", "a"),
            ("message_rules", "a"),
            ("releases", "inbox"),
            ("terms", "general"),
        ];
        for (kind, name) in kinds {
            let wrong = json!({"rules": 1});
            let wrong = [((kind.to_owned(), name.to_owned()), wrong)];
            assert_eq!(unusable(&wrong.into()), [kind]);
        }
    }
}
