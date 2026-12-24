// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Whether a movement fits in every limit, and what is said if it does not.

use std::cmp::Ordering;

use kit_ids::Instant;
use kit_money::{Money, MoneyError};

use crate::Code;
use crate::claim::{Check, Claim};
use crate::error::{LimitRefusal, PricingError, PricingRefusal, Reached};
use crate::limit::{Effect, Measure, Owner, Scope, Side};
use crate::period::Period;
use crate::request::LimitRequest;

/// What a counter holds at one moment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CounterState {
    /// What is used; for receivers their number, those of reserved movements included; for a
    /// balance the balance.
    pub(crate) used: i64,
    /// What is reserved.
    pub(crate) reserved: i64,
    /// The oldest movement that still counts in a rolling period.
    pub(crate) oldest: Option<Instant>,
    /// Whether the receiver of the movement counts already.
    pub(crate) knows_receiver: bool,
}

/// A limit that asks for more than the approval that there is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Demand {
    /// The name of the limit.
    pub limit: Code,
    /// Whose counter was used.
    pub scope: Scope,
    /// What it asks for.
    pub effect: Effect,
}

/// The answer of all limits together.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    /// The strictest limit that refuses.
    pub refusal: Option<LimitRefusal>,
    /// Limits above which the movement needs more than it has.
    pub demands: Vec<Demand>,
}

impl Verdict {
    /// The refusal as an error. A demand is none, because it can still be fulfilled.
    ///
    /// # Errors
    /// The refusal of the strictest limit.
    pub fn into_result(self) -> Result<Vec<Demand>, PricingError> {
        match self.refusal {
            Some(refusal) => Err(PricingRefusal::Limit(Box::new(refusal)).into()),
            None => Ok(self.demands),
        }
    }
}

/// A limit that a movement does not fit in.
struct Exceeded<'a> {
    check: &'a Check,
    needed: i64,
    left: i64,
    resets_at: Option<Instant>,
}

fn overflow() -> PricingError {
    MoneyError::Overflow.into()
}

impl CounterState {
    pub(crate) fn taken(&self, measure: Measure) -> Result<i64, PricingError> {
        match measure {
            // The number of receivers holds those of reserved movements already.
            Measure::Receivers => Ok(self.used),
            _ => self.used.checked_add(self.reserved).ok_or_else(overflow),
        }
    }
}

impl Claim {
    /// The time from which more is possible, if it ever is.
    pub(crate) fn resets_at(
        &self,
        state: &CounterState,
        at: Instant,
    ) -> Result<Option<Instant>, PricingError> {
        let Some(counter) = &self.counter else {
            return Ok(None);
        };
        let Some(length) = counter.period.rolling_millis() else {
            return Ok(counter.ends);
        };
        let start = state.oldest.unwrap_or(at).unix_millis();
        let end = start.checked_add(length).ok_or_else(overflow)?;
        let end = Instant::from_unix_millis(end);
        end.map(Some)
            .map_err(|_| PricingError::Request { field: "at" })
    }
}

/// Judges every claim with the state of its counter. The result does not depend on the order in
/// which limits stand in the rules.
///
/// # Errors
/// `BelowMinimum` for an amount below the minimum of a limit; `ChangedMeanwhile` if the free movement
/// that the price promised is gone, because the price must then be made again.
pub(crate) fn judge(
    request: &LimitRequest,
    claims: &[(&Claim, CounterState)],
) -> Result<Verdict, PricingError> {
    let mut refused: Option<Exceeded<'_>> = None;
    let mut demands: Vec<Demand> = Vec::new();
    check_minimum(request, claims)?;
    for (claim, state) in claims {
        let resets_at = claim.resets_at(state, request.at)?;
        for check in &claim.checks {
            let Some(maximum) = check.maximum else {
                continue;
            };
            let needed = if state.knows_receiver { 0 } else { claim.value };
            let left = maximum
                .checked_sub(state.taken(check.measure)?)
                .ok_or_else(overflow)?;
            if needed <= left {
                continue;
            }
            if check.is_free_movement {
                return Err(PricingError::ChangedMeanwhile);
            }
            if check.effect != Effect::Refuse {
                if !request.fulfilled.contains(&check.effect) {
                    let (limit, scope) = (check.limit.clone(), check.scope);
                    demands.push(Demand {
                        limit,
                        scope,
                        effect: check.effect,
                    });
                }
                continue;
            }
            let exceeded = Exceeded {
                check,
                needed,
                left,
                resets_at,
            };
            if refused
                .as_ref()
                .is_none_or(|known| exceeded.is_stricter(known))
            {
                refused = Some(exceeded);
            }
        }
    }
    demands.sort_by(|one, other| (one.effect, &one.limit).cmp(&(other.effect, &other.limit)));
    let refusal = refused
        .map(|exceeded| exceeded.refusal(request))
        .transpose()?;
    Ok(Verdict { refusal, demands })
}

/// Refuses an amount below a minimum, and names the smallest amount that all minimums allow.
/// A sender hears nothing about the minimum of the receiver.
fn check_minimum(
    request: &LimitRequest,
    claims: &[(&Claim, CounterState)],
) -> Result<(), PricingError> {
    let below = claims.iter().flat_map(|(claim, _)| {
        claim.checks.iter().filter_map(move |check| {
            let minimum = check.minimum.filter(|minimum| claim.value < *minimum)?;
            Some((check, minimum))
        })
    });
    let Some((check, minimum)) = below.max_by_key(|(check, minimum)| (check.side, *minimum)) else {
        return Ok(());
    };
    let currency = check
        .currency
        .ok_or(PricingError::Request { field: "amount" })?;
    if check.side == Side::Receiver && !request.receiver_approves {
        let refusal = LimitRefusal {
            limit: check.limit.clone(),
            scope: check.scope,
            movement_type: request.movement_type.clone(),
            side: check.side,
            reached: Reached::Receiver,
        };
        return Err(PricingRefusal::Limit(Box::new(refusal)).into());
    }
    let smallest = Money::new(currency, minimum);
    Err(PricingRefusal::BelowMinimum { smallest }.into())
}

impl Exceeded<'_> {
    /// The source hears about its own limits first. Then the limit decides that leaves the
    /// smallest part of the movement, and of equal ones the one that lasts longest.
    fn is_stricter(&self, other: &Self) -> bool {
        self.order(other) == Ordering::Less
    }

    fn order(&self, other: &Self) -> Ordering {
        let part = |one: &Self, other: &Self| {
            // Two 64-bit numbers always fit in 128 bits.
            i128::from(one.left.max(0)).saturating_mul(i128::from(other.needed.max(1)))
        };
        let end = |one: &Self| one.resets_at.map_or(i64::MAX, Instant::unix_millis);
        self.check
            .side
            .cmp(&other.check.side)
            .then_with(|| part(self, other).cmp(&part(other, self)))
            .then_with(|| end(other).cmp(&end(self)))
            .then_with(|| self.check.limit.cmp(&other.check.limit))
    }

    fn refusal(&self, request: &LimitRequest) -> Result<LimitRefusal, PricingError> {
        Ok(LimitRefusal {
            limit: self.check.limit.clone(),
            scope: self.check.scope,
            movement_type: request.movement_type.clone(),
            side: self.check.side,
            reached: self.reached(request)?,
        })
    }

    fn reached(&self, request: &LimitRequest) -> Result<Reached, PricingError> {
        let check = self.check;
        if check.side == Side::Receiver && !request.receiver_approves {
            return Ok(Reached::Receiver);
        }
        let Some(currency) = check.currency else {
            let allowed = u32::try_from(check.maximum.unwrap_or(0)).unwrap_or(u32::MAX);
            let resets_at = self.resets_at.ok_or_else(overflow)?;
            return Ok(Reached::Count { allowed, resets_at });
        };
        if check.measure == Measure::Balance {
            return Ok(Reached::OwnBalance);
        }
        let remaining = Money::new(currency, self.left.max(0));
        if check.owner == Owner::Customer {
            let taken = check
                .maximum
                .unwrap_or(0)
                .checked_sub(self.left)
                .ok_or_else(overflow)?;
            let total = taken.checked_add(self.needed).ok_or_else(overflow)?;
            return Ok(match check.waiting {
                Some((raised, starts_at)) if raised.is_none_or(|raised| total <= raised) => {
                    Reached::RaiseWaiting { starts_at }
                }
                _ => Reached::OwnLimit { remaining },
            });
        }
        Ok(
            match self.resets_at.filter(|_| check.period != Period::Movement) {
                Some(resets_at) => Reached::Amount {
                    remaining,
                    resets_at,
                },
                None => Reached::Payment { largest: remaining },
            },
        )
    }
}
