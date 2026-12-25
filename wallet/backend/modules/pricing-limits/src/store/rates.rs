// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stored rates, reference rates and open positions.
//!
//! A rate that is old, over, suspended, waiting or missing is refused. A quote keeps the value of
//! the rate that it was made with, because a stored rate never changes.

use kit_db::{RowId, Tx};
use kit_ids::{Instant, MovementId};
use kit_money::{Currency, Money, Ppm};

use super::{PricingLimits, broken, row, stored_instant};
use crate::error::{PricingError, PricingRefusal};
use crate::exchange::MidRate;
use crate::limit_rules::ReferenceRates;
use crate::queries::{
    AddPositionEntries, AddPositions, AddRate, AddRatePair, AddReferenceRate, ConfirmRate,
    LiftSuspension, ListRates, NewestRate, PositionEntries, Positions, RatePairOf,
    ReferenceRatesOfDay, SuspendPair,
};

/// The shortest and longest `pricing.rateMaxAge`: one minute and one day.
const AGES: std::ops::RangeInclusive<i64> = 60_000..=86_400_000;

/// Two different people: who asks and who confirms.
#[derive(Debug, Clone, Copy)]
pub struct TwoPeople<'a> {
    /// The member of staff who asked.
    pub requested_by: &'a str,
    /// The second person.
    pub confirmed_by: &'a str,
}

impl TwoPeople<'_> {
    fn check(self) -> Result<(), PricingError> {
        if self.requested_by == self.confirmed_by || self.requested_by.is_empty() {
            return Err(PricingError::Request {
                field: "confirmed_by",
            });
        }
        Ok(())
    }
}

/// A rate that a connector has read, or that staff enter.
#[derive(Debug, Clone)]
pub struct NewRate<'a> {
    /// The mid rate.
    pub mid: MidRate,
    /// Where it comes from.
    pub source: &'a str,
    /// When the source read it.
    pub read_at: Instant,
    /// Its end at the source.
    pub ends_at: Instant,
    /// `pricing.rateMaxJump` of the pair.
    pub max_jump: Ppm,
    /// For a rate entered by hand.
    pub entered_by: Option<TwoPeople<'a>>,
}

/// A rate with which quotes can be made now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsableRate {
    /// The mid rate.
    pub mid: MidRate,
    /// The moment after which it is over or too old. No quote lasts longer.
    pub ends_at: Instant,
}

/// One line of `pricing.ListRates`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRate {
    /// The key.
    pub id: RowId,
    /// The value as decimal text.
    pub mid: String,
    /// Where it comes from.
    pub source: String,
    /// Whether it waits for a confirmation.
    pub waiting: bool,
    /// When the source read it.
    pub read_at: Instant,
    /// Its end.
    pub ends_at: Instant,
    /// Who entered or confirmed it.
    pub people: Option<(String, String)>,
}

fn parse_rate(base: &str, quote: &str, mid: &str) -> Result<MidRate, PricingError> {
    let currency = |text| Currency::parse(text).map_err(|_| broken("rates"));
    MidRate::parse(currency(base)?, currency(quote)?, mid)
}

impl PricingLimits {
    /// Stores a rate. A connector's rate that jumps too far waits. A rate that two people stand
    /// for is usable and lifts a suspension. Answers whether it waits.
    ///
    /// # Errors
    /// `Request` for a time, a pair direction or people that are not possible.
    pub async fn add_rate(
        &self,
        tx: &mut Tx<'_>,
        rate: &NewRate<'_>,
    ) -> Result<bool, PricingError> {
        rate.entered_by.map(TwoPeople::check).transpose()?;
        if rate.read_at > self.clock.now() || rate.ends_at <= rate.read_at {
            return Err(PricingError::Request { field: "read_at" });
        }
        let (base, quote) = (rate.mid.base().code(), rate.mid.quote().code());
        tx.run::<AddRatePair>((base, quote)).await?;
        let mid = rate.mid.value_text();
        tx.run::<AddRate>((
            base,
            quote,
            &mid,
            rate.source,
            rate.read_at.unix_millis(),
            rate.ends_at.unix_millis(),
            "usable",
            i64::from(rate.max_jump.parts()),
            rate.entered_by.map(|people| people.requested_by),
            rate.entered_by.map(|people| people.confirmed_by),
        ))
        .await?;
        if rate.entered_by.is_some() {
            tx.run::<LiftSuspension>((base, quote)).await?;
        }
        let newest = tx
            .optional::<NewestRate>((base, quote, rate.read_at.unix_millis()))
            .await?;
        Ok(newest.is_some_and(|found| found.3 == "waiting"))
    }

    /// `pricing.ConfirmRate`: two people let a waiting rate be used.
    ///
    /// # Errors
    /// `NotFound` without such a rate; `ChangedMeanwhile` if it does not wait.
    pub async fn confirm_rate(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        people: TwoPeople<'_>,
    ) -> Result<(), PricingError> {
        people.check()?;
        let found = tx.optional::<RatePairOf>((id,)).await?;
        let (base, quote) = found.ok_or(PricingError::NotFound)?;
        let (asked, second) = (people.requested_by, people.confirmed_by);
        let changed = tx
            .run::<ConfirmRate>((id, asked, second, "usable", "waiting"))
            .await?;
        if changed != 1 {
            return Err(PricingError::ChangedMeanwhile);
        }
        tx.run::<LiftSuspension>((&base, &quote)).await?;
        Ok(())
    }

    /// Stops every quote of a pair at once. One person is enough, because it only refuses.
    ///
    /// # Errors
    /// `Db` if the store fails.
    pub async fn suspend_pair(
        &self,
        tx: &mut Tx<'_>,
        base: Currency,
        quote: Currency,
        by: &str,
    ) -> Result<(), PricingError> {
        let now = self.clock.now().unix_millis();
        tx.run::<SuspendPair>((base.code(), quote.code(), now, by))
            .await?;
        Ok(())
    }

    /// The rate with which a quote of this pair can be made now, in either direction.
    ///
    /// # Errors
    /// `RateNotAvailable` for a missing, old, over, suspended or waiting rate; `Request` for an
    /// age outside the range of the setting.
    pub async fn usable_rate(
        &self,
        tx: &mut Tx<'_>,
        from: Currency,
        to: Currency,
        max_age: i64,
    ) -> Result<UsableRate, PricingError> {
        if !AGES.contains(&max_age) {
            return Err(PricingError::Request {
                field: "pricing.rateMaxAge",
            });
        }
        let now = self.clock.now().unix_millis();
        let found = tx
            .optional::<NewestRate>((from.code(), to.code(), now))
            .await?;
        let none = || PricingError::from(PricingRefusal::RateNotAvailable);
        let (base, quote, mid, state, read_at, ends_at, suspended) = found.ok_or_else(none)?;
        let oldest = read_at.saturating_add(max_age);
        if suspended || state != "usable" || oldest < now || ends_at <= now {
            return Err(none());
        }
        Ok(UsableRate {
            mid: parse_rate(&base, &quote, &mid)?,
            ends_at: stored_instant(ends_at.min(oldest))?,
        })
    }

    /// `pricing.ListRates`: the newest rates of a pair with their history.
    ///
    /// # Errors
    /// `Db` if the store fails.
    pub async fn list_rates(
        &self,
        tx: &mut Tx<'_>,
        base: Currency,
        quote: Currency,
    ) -> Result<Vec<StoredRate>, PricingError> {
        let found = tx.all::<ListRates>((base.code(), quote.code())).await?;
        found
            .into_iter()
            .map(|(id, mid, source, state, read, ends, asked, second)| {
                Ok(StoredRate {
                    id,
                    mid,
                    source,
                    waiting: state == "waiting",
                    read_at: stored_instant(read)?,
                    ends_at: stored_instant(ends)?,
                    people: asked.zip(second),
                })
            })
            .collect()
    }

    /// Keeps the reference rate of a day. The first one of a day and pair stays.
    ///
    /// # Errors
    /// `Db` for a day that is no date.
    pub async fn add_reference_rate(
        &self,
        tx: &mut Tx<'_>,
        day: &str,
        rate: MidRate,
    ) -> Result<(), PricingError> {
        let (base, quote) = (rate.base().code(), rate.quote().code());
        tx.run::<AddReferenceRate>((day, base, quote, &rate.value_text()))
            .await?;
        Ok(())
    }

    /// The reference rates of a business day.
    ///
    /// # Errors
    /// `Db` if the store fails.
    pub async fn reference_rates(
        &self,
        tx: &mut Tx<'_>,
        day: &str,
    ) -> Result<ReferenceRates, PricingError> {
        let found = tx.all::<ReferenceRatesOfDay>((day,)).await?;
        let rates = found
            .iter()
            .map(|(base, quote, mid)| parse_rate(base, quote, mid))
            .collect::<Result<_, _>>()?;
        Ok(ReferenceRates::new(rates))
    }

    /// Adds what a movement changes of the open position, once, and answers the currencies whose
    /// position is then further from zero than `pricing.positionLimit` allows: for these an alert
    /// is due.
    ///
    /// # Errors
    /// `ChangedMeanwhile` for the same movement with other amounts.
    pub async fn record_position(
        &self,
        tx: &mut Tx<'_>,
        movement: MovementId,
        changes: &[Money],
        limits: &[Money],
    ) -> Result<Vec<Money>, PricingError> {
        let mut changes: Vec<(&str, i64)> = changes
            .iter()
            .filter(|change| change.minor_units() != 0)
            .map(|change| (change.currency().code(), change.minor_units()))
            .collect();
        changes.sort_unstable();
        let (currencies, units): (Vec<&str>, Vec<i64>) = changes.iter().copied().unzip();
        tx.run::<AddPositions>((&currencies,)).await?;
        let added = tx
            .run::<AddPositionEntries>((row(movement), &currencies, &units))
            .await?;
        if added == 0 {
            let known = tx.all::<PositionEntries>((row(movement),)).await?;
            let known = known.iter().map(|(code, units)| (code.as_str(), *units));
            if !known.eq(changes.iter().copied()) {
                return Err(PricingError::ChangedMeanwhile);
            }
        }
        let positions = self.positions(tx).await?;
        Ok(positions
            .into_iter()
            .filter(|held| {
                limits.iter().any(|limit| {
                    limit.currency() == held.currency()
                        && held.minor_units().unsigned_abs() > limit.minor_units().unsigned_abs()
                })
            })
            .collect())
    }

    /// The open position of each currency.
    ///
    /// # Errors
    /// `Db` if the store fails.
    pub async fn positions(&self, tx: &mut Tx<'_>) -> Result<Vec<Money>, PricingError> {
        let found = tx.all::<Positions>(()).await?;
        found
            .into_iter()
            .map(|(code, units)| {
                let currency = Currency::parse(&code).map_err(|_| broken("positions"))?;
                Ok(Money::new(currency, units))
            })
            .collect()
    }
}
