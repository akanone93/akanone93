// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `pricing.GetRemainingLimits`: what is still possible and when it is free again, from the same
//! claims with which limits are reserved.

use kit_db::Tx;
use kit_ids::Instant;
use kit_money::{Currency, Money};

use super::PricingLimits;
use super::limits::{balance_for, find_ids, read_states};
use crate::Code;
use crate::error::PricingError;
use crate::limit::{Effect, Measure, Scope, Side};
use crate::limit_rules::{LimitRules, ReferenceRates};
use crate::period::Period;
use crate::request::LimitRequest;

/// What one limit leaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remaining {
    /// The name of the limit.
    pub limit: Code,
    /// Whose counter is used.
    pub scope: Scope,
    /// The side of the movement.
    pub side: Side,
    /// What is counted.
    pub measure: Measure,
    /// Over which period.
    pub period: Period,
    /// What happens above the maximum.
    pub effect: Effect,
    /// The currency of an amount or a balance; nothing for a number.
    pub currency: Option<Currency>,
    /// The largest value.
    pub maximum: i64,
    /// What is still possible; never below zero.
    pub left: i64,
    /// When something that is used now is free again, if it ever is.
    pub free_at: Option<Instant>,
}

impl PricingLimits {
    /// What is left of every limit that counts a movement like this one. The amounts of the
    /// request only choose the limits that depend on an amount. Without a receiver, limits on a
    /// pair are left out.
    ///
    /// # Errors
    /// `Request` for a missing fact; `RateNotAvailable` without a reference rate.
    pub async fn remaining_limits(
        &self,
        tx: &mut Tx<'_>,
        rules: &LimitRules,
        rates: &ReferenceRates,
        request: &LimitRequest,
        receiver_balance: Option<Money>,
    ) -> Result<Vec<Remaining>, PricingError> {
        let mut request = request.clone();
        request.free = None;
        let has_receiver = request.counterparty.is_some();
        if !has_receiver {
            request.counterparty = Some(Code::parse("nobody")?);
        }
        let claims = self.claims(tx, rules, rates, &request).await?;
        let ids = find_ids(tx, &claims).await?;
        let balance = balance_for(&claims, rates, receiver_balance)?;
        let states = read_states(tx, &claims, &ids, request.at, balance).await?;
        let mut answer = Vec::new();
        for (claim, state) in claims.iter().zip(states) {
            let resets_at = claim.resets_at(&state, request.at)?;
            for check in &claim.checks {
                let is_pair = check.scope == Scope::Pair;
                let Some(maximum) = check.maximum.filter(|_| has_receiver || !is_pair) else {
                    continue;
                };
                let taken = if check.period == Period::Movement {
                    0
                } else {
                    state.taken(check.measure)?
                };
                answer.push(Remaining {
                    limit: check.limit.clone(),
                    scope: check.scope,
                    side: check.side,
                    measure: check.measure,
                    period: check.period,
                    effect: check.effect,
                    currency: check.currency,
                    maximum,
                    left: maximum.saturating_sub(taken).max(0),
                    free_at: resets_at.filter(|_| taken > 0),
                });
            }
        }
        Ok(answer)
    }
}
