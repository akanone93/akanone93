// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the country packs say about fees, taxes and limits, place by place.

use std::collections::{BTreeMap, BTreeSet};

use kit_money::{Currency, Money, MoneyError, Ppm};

use crate::condition::Condition;
use crate::finding::Finding;
use crate::limit::Limit;
use crate::{Code, LocalZone, Payer};

/// Which place decides about a value of a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlaceMark {
    /// The home country of the cell.
    Home,
    /// The residence of the customer.
    Customer,
    /// The place of the outlet, shop or cash machine.
    Outlet,
    /// The place of the merchant or company that sells.
    Seller,
}

impl PlaceMark {
    pub(crate) const ALL: [Self; 4] = [Self::Home, Self::Customer, Self::Outlet, Self::Seller];
}

/// The places of a movement. A place that a movement does not have is left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Places {
    /// The residence of the customer.
    pub customer: Option<Code>,
    /// The place of the outlet.
    pub outlet: Option<Code>,
    /// The place of the seller.
    pub seller: Option<Code>,
}

/// The value of a tax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaxValue {
    /// A share of the base.
    Share(Ppm),
    /// A fixed amount, named once for each currency in which the tax can be due.
    Fixed(Vec<Money>),
}

/// What a tax is calculated from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaxBase {
    /// Each fee.
    Fee,
    /// The amount of the movement.
    Amount,
}

/// Who pays a tax.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaxPayer {
    /// One party.
    Party(Payer),
    /// Whoever pays the fee, each for the own part.
    PayerOfFee,
}

/// A tax of a country pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tax {
    /// The name, the same in every pack that has this tax.
    pub code: Code,
    /// The place whose pack decides.
    pub place: PlaceMark,
    /// The movements for which it is due.
    pub when: Condition,
    /// What it is calculated from.
    pub base: TaxBase,
    /// How much it is.
    pub value: TaxValue,
    /// Due only if the base is above this amount, not at exactly this amount; named once for each
    /// currency. Empty if the tax is always due.
    pub threshold: Vec<Money>,
    /// Who pays it.
    pub payer: TaxPayer,
    /// The account of the tax in the ledger.
    pub account: Code,
}

/// The entry of a list of amounts for one currency.
fn in_currency(amounts: &[Money], currency: Currency) -> Option<Money> {
    amounts
        .iter()
        .copied()
        .find(|amount| amount.currency() == currency)
}

impl Tax {
    /// Whether the tax names every amount that it needs in this currency.
    pub(crate) fn is_complete_in(&self, currency: Currency) -> bool {
        let is_named = |amounts: &[Money]| in_currency(amounts, currency).is_some();
        (self.threshold.is_empty() || is_named(&self.threshold))
            && match &self.value {
                TaxValue::Share(_) => true,
                TaxValue::Fixed(amounts) => is_named(amounts),
            }
    }

    /// The tax on this base, rounded half to even once; zero up to the threshold.
    pub(crate) fn on(&self, base: Money) -> Result<Money, MoneyError> {
        let currency = base.currency();
        if !self.is_complete_in(currency) {
            return Err(MoneyError::CurrencyMismatch);
        }
        let is_due = in_currency(&self.threshold, currency)
            .is_none_or(|threshold| base.minor_units() > threshold.minor_units());
        if !is_due || base.minor_units() == 0 {
            return Ok(Money::new(currency, 0));
        }
        match &self.value {
            TaxValue::Share(share) => base.percentage(*share),
            TaxValue::Fixed(amounts) => {
                in_currency(amounts, currency).ok_or(MoneyError::CurrencyMismatch)
            }
        }
    }

    /// Whether the values of the tax are possible: no amount below zero, one for each currency.
    fn is_possible(&self) -> bool {
        let is_good = |amounts: &[Money]| {
            let mut seen = Vec::new();
            amounts.iter().all(|amount| {
                let is_new = !seen.contains(&amount.currency());
                seen.push(amount.currency());
                is_new && amount.minor_units() >= 0
            })
        };
        let follows_no_fee = self.base == TaxBase::Amount && self.payer == TaxPayer::PayerOfFee;
        !follows_no_fee
            && is_good(&self.threshold)
            && match &self.value {
                TaxValue::Share(_) => true,
                TaxValue::Fixed(amounts) => is_good(amounts),
            }
    }
}

/// The largest fee that the law allows for a movement and a band of amounts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeeMaximum {
    /// The type of the movement.
    pub movement_type: Code,
    /// The smallest and the largest amount of the band, both included.
    pub amounts: (i64, i64),
    /// The largest fee.
    pub largest: Money,
}

/// The values of one place, with everything that it takes from its country or its base already
/// filled in.
#[derive(Debug, Clone)]
pub struct PlaceRules {
    /// The time zone of the place.
    pub zone: LocalZone,
    /// `taxes.list`.
    pub taxes: Vec<Tax>,
    /// `limits.*`, `agents.*DayMax` and `devices.newDeviceMax` as limits of the owner `country`.
    pub limits: Vec<(PlaceMark, Limit)>,
    /// `fees.max`.
    pub fees_max: Vec<FeeMaximum>,
    /// `fees.notAbove`: the first movement type may not cost more than the second.
    pub fees_not_above: Vec<(Code, Code)>,
    /// `fees.increaseNoticeDays`.
    pub increase_notice_days: u16,
    /// `devices.limitRaiseDelayMinimum` in hours.
    pub raise_delay_hours: u16,
}

/// The packs of all places that the institution serves.
#[derive(Debug, Clone)]
pub struct Packs {
    home: Code,
    places: BTreeMap<Code, PlaceRules>,
}

impl Packs {
    /// The longest notice of a fee increase that any served place asks for, in days.
    pub(crate) fn increase_notice_days(&self) -> u16 {
        let days = self.places.values().map(|place| place.increase_notice_days);
        days.max().unwrap_or(0)
    }

    /// Joins the packs. Refuses a home without a pack, and a tax that two packs give to
    /// different places, because one movement could then pay it twice.
    ///
    /// # Errors
    /// `PlaceUnknown`, `SameCode`, `TaxFromTwoPlaces` or `Value`.
    pub fn new(home: Code, places: BTreeMap<Code, PlaceRules>) -> Result<Self, Finding> {
        if !places.contains_key(&home) {
            return Err(Finding::PlaceUnknown(home));
        }
        let mut marks: BTreeMap<&Code, PlaceMark> = BTreeMap::new();
        for rules in places.values() {
            let mut own = BTreeSet::new();
            for tax in &rules.taxes {
                if !own.insert(&tax.code) {
                    return Err(Finding::SameCode(tax.code.clone()));
                }
                if *marks.entry(&tax.code).or_insert(tax.place) != tax.place {
                    return Err(Finding::TaxFromTwoPlaces(tax.code.clone()));
                }
                if !tax.is_possible() {
                    return Err(Finding::Value(tax.code.clone()));
                }
            }
        }
        Ok(Self { home, places })
    }

    /// The home country of the cell.
    #[must_use]
    pub const fn home(&self) -> &Code {
        &self.home
    }

    /// The values of a place, or a finding if it is not served.
    pub(crate) fn rules(&self, place: &Code) -> Result<&PlaceRules, Finding> {
        self.places
            .get(place)
            .ok_or_else(|| Finding::PlaceUnknown(place.clone()))
    }

    pub(crate) fn all(&self) -> impl Iterator<Item = &PlaceRules> {
        self.places.values()
    }

    pub(crate) fn named(&self) -> impl Iterator<Item = (&Code, &PlaceRules)> {
        self.places.iter()
    }

    /// The pack of the home country, which alone decides about the largest fees.
    pub(crate) fn home_rules(&self) -> impl Iterator<Item = &PlaceRules> {
        self.places.get(&self.home).into_iter()
    }

    /// The pack that decides about values with this mark, if the movement has such a place.
    pub(crate) fn deciding<'a>(
        &'a self,
        places: &'a Places,
        mark: PlaceMark,
    ) -> Result<Option<&'a PlaceRules>, Finding> {
        let place = match mark {
            PlaceMark::Home => Some(&self.home),
            PlaceMark::Customer => places.customer.as_ref(),
            PlaceMark::Outlet => places.outlet.as_ref(),
            PlaceMark::Seller => places.seller.as_ref(),
        };
        place.map(|place| self.rules(place)).transpose()
    }

    /// The taxes for a movement: each from the one pack that its mark names.
    pub(crate) fn taxes<'a>(&'a self, places: &'a Places) -> Result<Vec<&'a Tax>, Finding> {
        let mut taxes = Vec::new();
        for mark in PlaceMark::ALL {
            if let Some(rules) = self.deciding(places, mark)? {
                taxes.extend(rules.taxes.iter().filter(|tax| tax.place == mark));
            }
        }
        Ok(taxes)
    }

    /// The limits for a movement: from the pack that the mark names and, where the home country
    /// has a limit with the same mark, also from there, so that the stricter one decides.
    pub(crate) fn limits<'a>(&'a self, places: &'a Places) -> Result<Vec<&'a Limit>, Finding> {
        let mut limits: Vec<&Limit> = Vec::new();
        for mark in PlaceMark::ALL {
            let deciding = [self.deciding(places, mark)?, self.places.get(&self.home)];
            for (_, limit) in deciding
                .into_iter()
                .flatten()
                .flat_map(|rules| &rules.limits)
                .filter(|(own, _)| *own == mark)
            {
                if !limits.contains(&limit) {
                    limits.push(limit);
                }
            }
        }
        Ok(limits)
    }

    /// The hours that a raise of the customer has to wait at least: the longer of the values of
    /// the own place and the home country.
    #[expect(
        dead_code,
        reason = "own limits and exceptions of one customer are not stored yet"
    )]
    pub(crate) fn raise_delay_hours(&self, customer: &Code) -> Result<u16, Finding> {
        let home = self.rules(&self.home)?.raise_delay_hours;
        Ok(self.rules(customer)?.raise_delay_hours.max(home))
    }
}
