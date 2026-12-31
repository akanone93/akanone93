// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `pricing-limits` knows of its cell: the newest signed snapshot, the country pack and
//! the level of a customer. What is not known now is nothing, and the module refuses then.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use configuration::Reader;
use kit_ids::PartyId;
use kit_money::Currency;
use pricing_limits::{
    Allowed, Calendar, Cell, Code, CodeField, Customer, Documents, Facts, History, Learned, Packs,
    PlaceRules, Places, Surroundings,
};
use serde_json::Value;
use standing::{Chosen, Release};

const REGISTER: &str = include_str!("../../../../registers/settings/pricing-limits.json");
/// The longest wait of a raise, the upper bound of the setting.
const LONGEST_WAIT: Duration = Duration::from_hours(72);
const HOUR: u64 = 3600;

/// Who knows the level of a customer. No answer is no level, with which nothing is allowed.
pub trait Levels: Send + Sync + 'static {
    /// Asks about this customer, for this operation.
    fn learn<'a>(&'a self, party: PartyId, purpose: &'a str) -> Learned<'a>;
    /// What was just learned, from 1 on.
    fn level(&self, party: PartyId) -> Option<u8>;
}

/// The rules of the home of the institution, as the engine reads them for its movements: a
/// price is shown by the same rules by which it is taken.
pub type HomeRules = Arc<dyn Fn(&Documents) -> Option<PlaceRules> + Send + Sync>;

/// The knowledge of the cell.
pub struct Prices {
    /// The newest snapshot.
    pub reader: Arc<Reader>,
    /// The currency of the institution.
    pub currency: Currency,
    /// The rules of its home.
    pub home: HomeRules,
    /// Who knows the customers.
    pub levels: Arc<dyn Levels>,
}

fn texts<'a>(document: &'a Value, name: &str) -> impl Iterator<Item = &'a str> {
    let list = document.get(name).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Value::as_str)
}

fn codes<'a>(all: impl Iterator<Item = &'a str>) -> Option<BTreeSet<Code>> {
    all.map(|text| Code::parse(text).ok()).collect()
}

/// The open products of this currency.
fn open<'a>(documents: &'a Documents, currency: Currency) -> Vec<&'a Value> {
    let all = documents.iter().filter(|((kind, _), _)| kind == "products");
    let open = |product: &&'a Value| {
        product.get("open").and_then(Value::as_bool) == Some(true)
            && product.get("currency").and_then(Value::as_str) == Some(currency.code())
    };
    all.map(|(_, product)| product).filter(open).collect()
}

impl Prices {
    /// The values of the module, only while the snapshot is known to be the newest.
    fn chosen(&self) -> Option<Chosen> {
        let ready = self.reader.ready();
        let release = ready.then(|| Release::of(&self.reader))?;
        Chosen::released(REGISTER, &release).ok()
    }

    fn country(&self) -> Option<Code> {
        Code::parse(&self.reader.pack().country).ok()
    }

    fn place(&self, documents: &Documents) -> Option<PlaceRules> {
        (self.home)(documents)
    }
}

impl Surroundings for Prices {
    fn allowed(&self, documents: &Documents) -> Option<Vec<Allowed>> {
        let products = open(documents, self.currency);
        let types: BTreeSet<&str> = products
            .iter()
            .flat_map(|product| texts(product, "movementTypes"))
            .collect();
        let one = |name: &str| {
            let with = || {
                let all = products.iter().copied();
                all.filter(move |product| texts(product, "movementTypes").any(|own| own == name))
            };
            Some(Allowed {
                movement_type: Code::parse(name).ok()?,
                currency: self.currency,
                received_currency: None,
                channels: codes(with().flat_map(|product| texts(product, "channels")))?,
                roles: codes(std::iter::once("customer"))?,
                levels: codes(with().flat_map(|product| texts(product, "levels")))?,
                amounts: (1, i64::MAX),
            })
        };
        types.into_iter().map(one).collect()
    }

    fn packs(&self, documents: &Documents) -> Option<Packs> {
        let (country, home) = (self.country()?, self.place(documents)?);
        Packs::new(country.clone(), BTreeMap::from([(country, home)])).ok()
    }

    fn calendar(&self, documents: &Documents) -> Option<Calendar> {
        Calendar::new(self.place(documents)?.zone, 1).ok()
    }

    /// The movements of the past belong to `movement`; without them no trial is run. The limits
    /// of one currency need no rates.
    fn history(&self) -> Option<History> {
        Some(History::default())
    }
}

impl Cell for Prices {
    fn documents(&self) -> Option<Documents> {
        let ready = self.reader.ready();
        ready.then(|| self.reader.snapshot().documents.clone())
    }

    fn learn<'t>(&'t self, party: PartyId, purpose: &'t str) -> Learned<'t> {
        self.levels.learn(party, purpose)
    }

    fn customer(&self, party: PartyId) -> Option<Customer> {
        let level = self.levels.level(party).filter(|level| *level > 0)?;
        let level = Code::parse(&format!("level{level}")).ok()?;
        Some(Customer {
            facts: Facts::default().with(CodeField::Level, level),
            places: Places {
                customer: Some(self.country()?),
                outlet: None,
                seller: None,
            },
            home: self.place(&self.documents()?)?,
        })
    }

    /// The wait of the institution, never below the least that the country asks for.
    fn raise_delay(&self, _: PartyId) -> Option<i64> {
        let chosen = self.chosen()?;
        let own = chosen.span("pricing.limitRaiseDelay").ok()?;
        let least = self.place(&self.documents()?)?.raise_delay_hours;
        let least = Duration::from_secs(u64::from(least).checked_mul(HOUR)?);
        let wait = own.max(least);
        (wait <= LONGEST_WAIT).then(|| i64::try_from(wait.as_millis()).ok())?
    }

    fn rate_rules(&self) -> Option<(i64, u32)> {
        let chosen = self.chosen()?;
        let age = chosen.span("pricing.rateMaxAge").ok()?;
        let percent = chosen.count("pricing.rateMaxJump").ok()?;
        Some((
            i64::try_from(age.as_millis()).ok()?,
            percent.checked_mul(10_000)?,
        ))
    }

    fn languages(&self) -> Option<Vec<String>> {
        let documents = self.documents()?;
        let named = documents
            .iter()
            .find(|((kind, _), _)| kind == "institution");
        let named: Vec<String> = texts(named?.1, "languages").map(str::to_owned).collect();
        (!named.is_empty()).then_some(named)
    }
}
