// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Own limits, chosen hours and temporary limits of one customer.
//!
//! A change that is stricter holds at once. A change that allows more waits. The database holds
//! both rules again.

use kit_db::Tx;
use kit_ids::Instant;
use kit_money::{Currency, Money};

use super::{PricingLimits, broken, stored_instant};
use crate::Code;
use crate::error::PricingError;
use crate::facts::Facts;
use crate::limit::{Limit, Scope};
use crate::limit_rules::LimitRules;
use crate::period::{DayWindow, Period};
use crate::place::PlaceRules;
use crate::queries::{
    AddOwnHours, AddOwnLimit, AddTemporaryLimit, CancelHourRaises, CancelLimitRaises, OwnHours,
    OwnLimits, TemporaryLimits, WriteOwnHours, WriteOwnLimit,
};
use crate::request::{LimitSide, OwnValue, Personal};

/// The longest waiting time that the setting allows: 72 hours.
const LONGEST_DELAY: i64 = 259_200_000;

/// What a change of a customer does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnChange {
    /// The new value holds now.
    Now,
    /// The new value allows more; the customer is told now and again when it starts.
    Waits {
        /// The start.
        starts_at: Instant,
    },
}

/// `pricing.SetOwnLimit`.
#[derive(Debug, Clone)]
pub struct OwnLimitChange {
    /// The customer.
    pub party: Code,
    /// The group of movements.
    pub group: Code,
    /// `Movement` or `Day`.
    pub period: Period,
    /// The largest amount, or nothing for no own limit.
    pub maximum: Option<Money>,
    /// `pricing.limitRaiseDelay` of the customer in milliseconds.
    pub raise_delay: i64,
}

/// `pricing.GrantTemporaryLimit`: a higher limit for one customer and a set time.
#[derive(Debug, Clone)]
pub struct TemporaryGrant<'a> {
    /// The customer.
    pub party: Code,
    /// The limit of the institution or of a product.
    pub limit: Code,
    /// The new maximum, in the unit of the limit.
    pub maximum: i64,
    /// The end.
    pub until: Instant,
    /// Why.
    pub reason: &'a str,
    /// The member of staff who asked.
    pub requested_by: &'a str,
    /// The second person.
    pub confirmed_by: &'a str,
    /// The facts about the customer, for the limits of the pack.
    pub facts: &'a Facts,
    /// The rules of the place of the customer.
    pub place: &'a PlaceRules,
}

fn delayed(at: Instant, delay: i64) -> Result<Instant, PricingError> {
    let refused = PricingError::Request {
        field: "raise_delay",
    };
    if !(0..=LONGEST_DELAY).contains(&delay) {
        return Err(refused);
    }
    at.unix_millis()
        .checked_add(delay)
        .and_then(|millis| Instant::from_unix_millis(millis).ok())
        .ok_or(refused)
}

fn own_period(period: Period) -> Result<&'static str, PricingError> {
    match period {
        Period::Movement | Period::Day => Ok(period.as_str()),
        _ => Err(PricingError::Request { field: "period" }),
    }
}

/// The value that holds now, and the waiting one if its start is still ahead.
fn held<T>(now: i64, set: T, waiting: Option<(T, i64)>) -> (T, Option<(T, i64)>) {
    match waiting {
        Some((value, start)) if start <= now => (value, None),
        waiting => (set, waiting),
    }
}

fn window(from: i64, to: i64) -> Result<DayWindow, PricingError> {
    let minute = |value| u16::try_from(value).map_err(|_| broken("OwnHours"));
    DayWindow::new(minute(from)?, minute(to)?)
}

/// The amounts of an own limit in storage. Nothing stands for no limit, the largest of all.
fn size(amount: Option<i64>) -> i64 {
    amount.unwrap_or(i64::MAX)
}

impl PricingLimits {
    /// `pricing.SetOwnLimit`. A lower value holds at once and drops a waiting raise; a higher
    /// one starts after the delay and replaces an earlier waiting one.
    ///
    /// # Errors
    /// `Request` for a group, period, amount or delay that is not possible.
    pub async fn set_own_limit(
        &self,
        tx: &mut Tx<'_>,
        rules: &LimitRules,
        change: &OwnLimitChange,
    ) -> Result<OwnChange, PricingError> {
        let currency = rules.set().own_currency;
        let group = rules.own_group(&change.group);
        let group = group.ok_or(PricingError::Request { field: "group" })?;
        let wanted = match change.maximum {
            None => None,
            Some(money) if money.currency() == currency && money.minor_units() >= 0 => {
                Some(money.minor_units())
            }
            Some(_) => return Err(PricingError::Request { field: "maximum" }),
        };
        let period = own_period(change.period)?;
        let at = self.clock.now();
        let start = delayed(at, change.raise_delay)?;
        let (party, group, now) = (change.party.as_str(), group.code.as_str(), at.unix_millis());
        tx.run::<AddOwnLimit>((party, group, period, currency.code(), now))
            .await?;
        let found = tx.all::<OwnLimits>((party,)).await?;
        let found = found
            .into_iter()
            .find(|row| row.0 == group && row.1 == period);
        let (.., amount, stored, waiting, from) = found.ok_or_else(|| broken("OwnLimits"))?;
        if stored != currency.code() {
            return Err(PricingError::Request { field: "currency" });
        }
        let (current, _) = held(now, amount, from.map(|from| (waiting, from)));
        let (amount, waiting, from, answer) = if size(wanted) <= size(current) {
            (wanted, None, None, OwnChange::Now)
        } else if start == at {
            // Without a delay the raise starts now, as a waiting value that is due.
            (current, wanted, Some(now), OwnChange::Now)
        } else {
            let answer = OwnChange::Waits { starts_at: start };
            (current, wanted, Some(start.unix_millis()), answer)
        };
        tx.run::<WriteOwnLimit>((party, group, period, amount, waiting, from, now))
            .await?;
        Ok(answer)
    }

    /// Chooses the hours of a limit among those that the pack offers. Hours that hold longer
    /// act at once; shorter ones after `devices.limitRaiseDelayMinimum`.
    ///
    /// # Errors
    /// `Request` for a limit without hours or a choice that is not offered.
    pub async fn set_own_hours(
        &self,
        tx: &mut Tx<'_>,
        limit: &Limit,
        party: &Code,
        choice: DayWindow,
        raise_delay: i64,
    ) -> Result<OwnChange, PricingError> {
        let refused = PricingError::Request {
            field: "limits.windows",
        };
        let offered = limit.hours.as_ref().ok_or(refused.clone())?;
        if choice != offered.hours && !offered.choices.contains(&choice) {
            return Err(refused);
        }
        let at = self.clock.now();
        let start = delayed(at, raise_delay)?;
        let (party, code, now) = (party.as_str(), limit.code.as_str(), at.unix_millis());
        let (from, to) = offered.hours.minutes();
        tx.run::<AddOwnHours>((party, code, i64::from(from), i64::from(to), now))
            .await?;
        let found = tx.all::<OwnHours>((party,)).await?;
        let found = found.into_iter().find(|row| row.0 == code);
        let (_, set, to, waiting, starts) = found.ok_or_else(|| broken("OwnHours"))?;
        let (current, _) = held(now, set, waiting.zip(starts));
        let (chosen_from, chosen_to) = choice.minutes();
        if i64::from(chosen_to) != to {
            return Err(refused);
        }
        let chosen = i64::from(chosen_from);
        let longer = window(chosen, to)?.includes(window(current, to)?);
        let (set, waiting, starts, answer) = if longer {
            (chosen, None, None, OwnChange::Now)
        } else if start == at {
            (current, Some(chosen), Some(now), OwnChange::Now)
        } else {
            let answer = OwnChange::Waits { starts_at: start };
            (current, Some(chosen), Some(start.unix_millis()), answer)
        };
        tx.run::<WriteOwnHours>((party, code, set, waiting, starts, now))
            .await?;
        Ok(answer)
    }

    /// `pricing.CancelLimitRaise` for every waiting raise of a party, and what a recovery, a new
    /// device or a report of fraud calls. Answers how many were dropped.
    ///
    /// # Errors
    /// `Db` if the store fails.
    pub async fn cancel_waiting_raises(
        &self,
        tx: &mut Tx<'_>,
        party: &Code,
    ) -> Result<u64, PricingError> {
        let now = self.clock.now().unix_millis();
        let limits = tx.run::<CancelLimitRaises>((party.as_str(), now)).await?;
        let hours = tx.run::<CancelHourRaises>((party.as_str(), now)).await?;
        Ok(limits.saturating_add(hours))
    }

    /// `pricing.GrantTemporaryLimit`: never above what a pack allows this customer.
    ///
    /// # Errors
    /// `Request` for an unknown limit, an end in the past or one person twice;
    /// `RuleSetInvalid` above the pack.
    pub async fn grant_temporary_limit(
        &self,
        tx: &mut Tx<'_>,
        rules: &LimitRules,
        grant: &TemporaryGrant<'_>,
    ) -> Result<(), PricingError> {
        let limit = rules.own_limit(&grant.limit);
        let limit = limit.ok_or(PricingError::Request { field: "limit" })?;
        let at = self.clock.now();
        let is_two = grant.requested_by != grant.confirmed_by
            && ![grant.requested_by, grant.confirmed_by].contains(&grant.party.as_str());
        if !is_two {
            return Err(PricingError::Request {
                field: "confirmed_by",
            });
        }
        if grant.until <= at || grant.reason.trim().is_empty() || grant.maximum <= 0 {
            return Err(PricingError::Request { field: "grant" });
        }
        rules
            .check_exception(limit, grant.maximum, grant.facts, grant.place)
            .map_err(PricingError::from)?;
        tx.run::<AddTemporaryLimit>((
            grant.party.as_str(),
            limit.code.as_str(),
            grant.maximum,
            limit.currency.map_or("XXX", Currency::code),
            at.unix_millis(),
            grant.until.unix_millis(),
            grant.reason,
            grant.requested_by,
            grant.confirmed_by,
        ))
        .await?;
        Ok(())
    }

    /// What one side of a movement has of its own at this moment.
    pub(super) async fn personal(
        tx: &mut Tx<'_>,
        rules: &LimitRules,
        side: Option<&LimitSide>,
        at: Instant,
    ) -> Result<Personal, PricingError> {
        let mut personal = Personal::default();
        let Some(party) = side.and_then(|side| side.keys.get(&Scope::Party)) else {
            return Ok(personal);
        };
        let (party, now) = (party.as_str(), at.unix_millis());
        for (group, period, amount, currency, waiting, from) in
            tx.all::<OwnLimits>((party,)).await?
        {
            let (amount, waiting) = held(now, amount, from.map(|from| (waiting, from)));
            let currency = Currency::parse(&currency).map_err(|_| broken("OwnLimits"))?;
            let money = |units: i64| Money::new(currency, units);
            let waiting = match waiting {
                Some((raised, start)) => Some((raised.map(money), stored_instant(start)?)),
                None => None,
            };
            personal.own.push(OwnValue {
                group: Code::parse(&group)?,
                period: if period == "day" {
                    Period::Day
                } else {
                    Period::Movement
                },
                maximum: amount.map(money),
                waiting,
            });
        }
        for (limit, from, to, waiting, starts) in tx.all::<OwnHours>((party,)).await? {
            let (from, _) = held(now, from, waiting.zip(starts));
            personal
                .hours
                .push((Code::parse(&limit)?, window(from, to)?));
        }
        for (limit, maximum, currency) in tx.all::<TemporaryLimits>((party, now)).await? {
            let limit = Code::parse(&limit)?;
            // A grant in another unit than the limit has today says nothing about it.
            let same_unit = rules
                .own_limit(&limit)
                .is_some_and(|known| known.currency.map_or("XXX", Currency::code) == currency);
            if same_unit {
                personal.temporary.push((limit, maximum));
            }
        }
        Ok(personal)
    }
}
