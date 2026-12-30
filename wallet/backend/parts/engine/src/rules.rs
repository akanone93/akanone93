// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rules of each movement type, made from a signed snapshot and the signed country pack.
//! What cannot be made gives no rules: the type is off.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use configuration::checks::Documents;
use configuration::pack::Pack;
use configuration::{Compile, Reader, Rulebook};
use kit_ids::Clock;
use kit_money::Currency;
use pricing_limits::{
    Allowed, Calendar, CheckedFees, Code, LimitRules, Packs, ReferenceRates, fees, limits,
    place_rules,
};
use serde_json::Value;

use crate::values::Values;

/// `movement.quoteLifetime` and `movement.duplicateWindow` as the document states them.
const QUOTE_MS: i64 = 120_000;
const DUPLICATE_MS: i64 = 600_000;
/// `movement.submitWait` as the document states it.
const SUBMIT_WAIT_MS: u64 = 5_000;
/// The rules of approval of an institution, which nothing reads yet.
const APPROVAL_RULES: &str = "movement.approvalRules";

/// Makes the rules of a snapshot.
pub struct Compiler {
    /// The country pack, whose signature was checked.
    pub pack: Pack,
    /// Time, for the day on which values apply.
    pub clock: Arc<dyn Clock>,
    /// The currency of the institution.
    pub currency: Currency,
}

struct Product<'a> {
    code: &'a str,
    types: Vec<&'a str>,
    levels: Vec<&'a str>,
    channels: Vec<&'a str>,
    fees: &'a str,
    limits: &'a str,
}

fn texts<'a>(document: &'a Value, name: &str) -> Vec<&'a str> {
    let list = document.get(name).and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// The open products with this currency.
fn products<'a>(documents: &'a Documents, currency: &str) -> Vec<Product<'a>> {
    documents
        .iter()
        .filter(|((kind, _), document)| {
            kind == "products"
                && document.get("open").and_then(Value::as_bool) == Some(true)
                && document.get("currency").and_then(Value::as_str) == Some(currency)
        })
        .filter_map(|((_, code), document)| {
            Some(Product {
                code,
                types: texts(document, "movementTypes"),
                levels: texts(document, "levels"),
                channels: texts(document, "channels"),
                fees: document.get("fees")?.as_str()?,
                limits: document.get("limits")?.as_str()?,
            })
        })
        .collect()
}

fn codes<'a>(all: impl Iterator<Item = &'a str>) -> Result<BTreeSet<Code>, String> {
    all.map(|text| Code::parse(text).map_err(|_| "code".to_owned()))
        .collect()
}

impl Compiler {
    fn rules(
        &self,
        documents: &Documents,
        all: &[Product<'_>],
        name: &str,
    ) -> Result<movement::Rules, String> {
        let of_type: Vec<&Product<'_>> = all.iter().filter(|p| p.types.contains(&name)).collect();
        let first = of_type.first().ok_or("products")?;
        let same = |p: &&Product<'_>| p.fees == first.fees && p.limits == first.limits;
        // Two sets of rules for one type cannot be told apart by type and currency.
        if !of_type.iter().all(same) {
            return Err("products".to_owned());
        }
        let document = |kind: &str, name: &str| {
            let found = documents.get(&(kind.to_owned(), name.to_owned()));
            found.ok_or_else(|| format!("{kind}/{name}"))
        };
        let day: String = self.clock.now().to_string().chars().take(10).collect();
        let open: Vec<String> = of_type.iter().map(|p| p.code.to_owned()).collect();
        let values = Values {
            pack: &self.pack,
            documents,
            products: &open,
            day: &day,
            currency: self.currency,
        };
        // A rule that asks for more approval and is not applied would open what it closes.
        if values.states(APPROVAL_RULES) {
            return Err(APPROVAL_RULES.to_owned());
        }
        let home = place_rules(&values, &[self.currency]).map_err(|e| e.to_string())?;
        let calendar = Calendar::new(home.zone.clone(), 1).map_err(|_| "week")?;
        let country = Code::parse(&self.pack.country).map_err(|_| "country")?;
        let packs =
            Packs::new(country.clone(), BTreeMap::from([(country, home)])).map_err(|_| "pack")?;
        let allowed = [Allowed {
            movement_type: Code::parse(name).map_err(|_| "code")?,
            currency: self.currency,
            received_currency: None,
            channels: codes(of_type.iter().flat_map(|p| p.channels.iter().copied()))?,
            roles: codes(std::iter::once("customer"))?,
            levels: codes(of_type.iter().flat_map(|p| p.levels.iter().copied()))?,
            amounts: (1, i64::MAX),
        }];
        let schedule = fees(document("fees", first.fees)?).map_err(|_| "fees")?;
        let set = limits(document("limits", first.limits)?).map_err(|_| "limits")?;
        let fees = CheckedFees::check(schedule, &allowed, &packs).map_err(|_| "fees")?;
        let limits =
            LimitRules::check(set, &allowed, packs.clone(), calendar).map_err(|_| "limits")?;
        Ok(movement::Rules {
            fees: Arc::new(fees),
            packs: Arc::new(packs),
            limits: Arc::new(limits),
            rates: ReferenceRates::default(),
            approve_plus_from: None,
            quote_lifetime_ms: QUOTE_MS,
            duplicate_window_ms: DUPLICATE_MS,
            submit_wait_ms: SUBMIT_WAIT_MS,
            approvals: Vec::new(),
            barred: movement::Barred::default(),
        })
    }
}

impl Compile for Compiler {
    fn compile(&self, documents: &Documents) -> Result<Rulebook, String> {
        let all = products(documents, self.currency.code());
        let types: BTreeSet<&str> = all.iter().flat_map(|p| p.types.iter().copied()).collect();
        let mut book = Rulebook::new();
        for name in types {
            // A type whose rules cannot be made is left out, so it is off.
            if let Ok(rules) = self.rules(documents, &all, name) {
                book.insert(name.to_owned(), vec![(self.currency, rules)]);
            }
        }
        Ok(book)
    }
}

/// The rules of the newest snapshot, only while it is known to be the newest.
pub struct Current(pub Arc<Reader>);

impl movement::Configuration for Current {
    fn rules(&self, movement_type: &str, currency: Currency) -> Option<movement::Rules> {
        let fresh = self.0.ready();
        fresh.then(|| movement::Configuration::rules(&*self.0, movement_type, currency))?
    }

    /// The calendar of the institution is not read yet, so there is no quote to outside.
    fn execution_day(
        &self,
        _: &str,
        _: Currency,
        _: kit_ids::Instant,
    ) -> Option<movement::ExecutionDay> {
        None
    }

    fn submit_wait_ms(&self) -> u64 {
        SUBMIT_WAIT_MS
    }
}
