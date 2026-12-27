// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The `Compile` of the program: the rules of movements. Fee and limit documents belong to
//! `pricing-limits`, which has no kind of document in `configuration` yet, so the program
//! holds the values here. Without a snapshot with an institution nothing is compiled.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use configuration::checks::Documents;
use configuration::{Compile, Rulebook};
use kit_money::{Currency, Instant, Ppm};
use movement::Rules;
use pricing_limits as pricing;

const TYPES: [&str; 2] = ["p2p_transfer", "own_transfer"];

/// The values of the fees and limits of one institution, in one currency.
#[derive(Clone, Debug)]
pub struct Tariffs {
    /// The currency.
    pub currency: Currency,
    /// The place of the customers.
    pub home: &'static str,
    /// Time zone of the place as a rule of POSIX.
    pub zone: &'static str,
    /// Fixed fee of a transfer to another person, in minor units, paid by the sender.
    pub fee: i64,
    /// Tax on the fee.
    pub tax_ppm: i32,
    /// The most that one person sends in a day, in minor units.
    pub daily: i64,
    /// The most that one movement carries, in minor units.
    pub largest: i64,
    /// `movement.quoteLifetime` in milliseconds.
    pub quote_lifetime_ms: i64,
    /// How long a second payment like the first is asked about, in milliseconds.
    pub duplicate_window_ms: i64,
    /// Days between the notice of a higher fee and its start.
    pub increase_notice_days: u16,
    /// Hours before a limit that a person has raised holds.
    pub raise_delay_hours: u16,
}

fn code(text: &str) -> Result<pricing::Code, String> {
    pricing::Code::parse(text).map_err(|error| format!("code {text}: {error}"))
}

fn codes(list: &[&str]) -> Result<BTreeSet<pricing::Code>, String> {
    list.iter().map(|text| code(text)).collect()
}

impl Tariffs {
    fn packs(&self) -> Result<pricing::Packs, String> {
        let tax = pricing::Tax {
            code: code("service")?,
            place: pricing::PlaceMark::Home,
            when: pricing::Condition::always(),
            base: pricing::TaxBase::Fee,
            value: pricing::TaxValue::Share(Ppm::new(self.tax_ppm).map_err(|e| e.to_string())?),
            threshold: Vec::new(),
            payer: pricing::TaxPayer::PayerOfFee,
            account: code("2500")?,
        };
        let home = pricing::PlaceRules {
            zone: pricing::LocalZone::with_rule(self.zone).map_err(|e| format!("{e:?}"))?,
            taxes: vec![tax],
            limits: Vec::new(),
            fees_max: Vec::new(),
            fees_not_above: Vec::new(),
            increase_notice_days: self.increase_notice_days,
            raise_delay_hours: self.raise_delay_hours,
        };
        let places = BTreeMap::from([(code(self.home)?, home)]);
        pricing::Packs::new(code(self.home)?, places).map_err(|e| format!("{e:?}"))
    }

    fn allowed(&self) -> Result<Vec<pricing::Allowed>, String> {
        TYPES
            .iter()
            .map(|kind| {
                Ok(pricing::Allowed {
                    movement_type: code(kind)?,
                    currency: self.currency,
                    received_currency: None,
                    channels: codes(&["app"])?,
                    roles: codes(&["customer"])?,
                    levels: codes(&["level2"])?,
                    amounts: (1, self.largest),
                })
            })
            .collect()
    }

    fn fee_rule(
        &self,
        name: &str,
        kind: &str,
        charges: Vec<pricing::Charge>,
    ) -> Result<pricing::FeeRule, String> {
        let movement = pricing::CodeField::MovementType;
        Ok(pricing::FeeRule {
            code: code(name)?,
            currency: self.currency,
            when: pricing::Condition::is(movement, [code(kind)?]),
            charges,
            free: None,
            give_back: pricing::GiveBack::Full,
        })
    }

    fn fees(&self, from: Instant) -> Result<pricing::FeeSchedule, String> {
        let charge = pricing::Charge {
            code: code("transfer_fee")?,
            tariff: pricing::Tariff {
                kind: pricing::TariffKind::Fixed(self.fee),
                minimum: None,
                maximum: None,
            },
            payer: pricing::ChargePayer::One(pricing::Payer::Source),
        };
        Ok(pricing::FeeSchedule {
            code: code("fees")?,
            version: 1,
            effective_from: from,
            rules: vec![
                self.fee_rule("p2p", "p2p_transfer", vec![charge])?,
                self.fee_rule("own", "own_transfer", Vec::new())?,
            ],
        })
    }

    fn limits(&self, from: Instant) -> Result<pricing::LimitSet, String> {
        let limit = pricing::Limit {
            code: code("daily")?,
            measure: pricing::Measure::Amount,
            scope: pricing::Scope::Party,
            side: pricing::Side::Source,
            period: pricing::Period::Day,
            group: pricing::Group {
                code: code("all")?,
                movement_types: None,
            },
            when: pricing::Condition::always(),
            minimum: None,
            maximum: Some(self.daily),
            currency: Some(self.currency),
            effect: pricing::Effect::Refuse,
            owner: pricing::Owner::Institution,
            frees_on_return: true,
            hours: None,
        };
        Ok(pricing::LimitSet {
            code: code("limits")?,
            version: 1,
            effective_from: from,
            limits: vec![limit],
            own_groups: Vec::new(),
            own_currency: self.currency,
        })
    }

    fn rules(&self) -> Result<Rules, String> {
        let from = Instant::parse("2026-01-01T00:00:00.000Z").map_err(|e| e.to_string())?;
        let (packs, allowed) = (self.packs()?, self.allowed()?);
        let fees = pricing::CheckedFees::check(self.fees(from)?, &allowed, &packs)
            .map_err(|e| format!("{e:?}"))?;
        let zone = pricing::LocalZone::with_rule(self.zone).map_err(|e| format!("{e:?}"))?;
        let calendar = pricing::Calendar::new(zone, 1).map_err(|e| format!("{e:?}"))?;
        let set = self.limits(from)?;
        let limits = pricing::LimitRules::check(set, &allowed, packs.clone(), calendar)
            .map_err(|e| format!("{e:?}"))?;
        Ok(Rules {
            fees: Arc::new(fees),
            packs: Arc::new(packs),
            limits: Arc::new(limits),
            rates: pricing::ReferenceRates::default(),
            approve_plus_from: None,
            quote_lifetime_ms: self.quote_lifetime_ms,
            duplicate_window_ms: self.duplicate_window_ms,
            submit_wait_ms: 5_000,
            approvals: Vec::new(),
            barred: movement::Barred::default(),
        })
    }
}

impl Compile for Tariffs {
    fn compile(&self, documents: &Documents) -> Result<Rulebook, String> {
        let institution = ("institution".to_owned(), "default".to_owned());
        if !documents.contains_key(&institution) {
            return Err("institution.default".to_owned());
        }
        let rules = self.rules()?;
        let of_type = |kind: &&str| ((*kind).to_owned(), vec![(self.currency, rules.clone())]);
        Ok(TYPES.iter().map(of_type).collect())
    }
}
