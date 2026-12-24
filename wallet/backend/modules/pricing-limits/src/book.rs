// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Counters in memory, for trial runs of rules and for checks without a database.

use std::collections::{BTreeMap, VecDeque};

use kit_ids::Instant;
use kit_money::{Money, MoneyError};

use crate::Code;
use crate::claim::{Claim, CounterKey};
use crate::error::PricingError;
use crate::judge::{CounterState, Verdict, judge};
use crate::limit::Measure;
use crate::limit_rules::{LimitRules, ReferenceRates};
use crate::request::{LimitRequest, Personal};

/// Counters that start empty and are filled by movements in the order of their time.
#[derive(Debug, Clone, Default)]
pub struct CounterBook(BTreeMap<CounterKey, Held>);

#[derive(Debug, Clone, Default)]
struct Held {
    used: i64,
    /// Only kept for rolling periods.
    movements: VecDeque<(Instant, i64)>,
    /// The latest movement to each receiver.
    receivers: BTreeMap<Code, Instant>,
}

impl Held {
    /// Drops what has left a rolling period at this moment.
    fn roll(&mut self, length: Option<i64>, at: Instant) -> Result<(), PricingError> {
        let Some(length) = length else { return Ok(()) };
        let start = at
            .unix_millis()
            .checked_sub(length)
            .ok_or(MoneyError::Overflow)?;
        while let Some((_, value)) = self
            .movements
            .pop_front_if(|(movement, _)| movement.unix_millis() <= start)
        {
            self.used = self.used.checked_sub(value).ok_or(MoneyError::Overflow)?;
        }
        self.receivers
            .retain(|_, latest| latest.unix_millis() > start);
        Ok(())
    }

    fn state(&self, claim: &Claim) -> CounterState {
        let knows_receiver = claim
            .receiver
            .as_ref()
            .is_some_and(|receiver| self.receivers.contains_key(receiver));
        let is_on_receivers = claim.receiver.is_some();
        let receivers = i64::try_from(self.receivers.len()).unwrap_or(i64::MAX);
        CounterState {
            used: if is_on_receivers {
                receivers
            } else {
                self.used
            },
            reserved: 0,
            oldest: self.movements.front().map(|(at, _)| *at),
            knows_receiver,
        }
    }

    fn take(&mut self, claim: &Claim, is_rolling: bool, at: Instant) -> Result<(), PricingError> {
        self.used = self
            .used
            .checked_add(claim.value)
            .ok_or(MoneyError::Overflow)?;
        if is_rolling {
            self.movements.push_back((at, claim.value));
        }
        if let Some(receiver) = &claim.receiver {
            self.receivers.insert(receiver.clone(), at);
        }
        Ok(())
    }
}

impl CounterBook {
    /// Judges a movement and counts it if every limit allows it. A receiver without a known
    /// balance is taken as one without money.
    ///
    /// # Errors
    /// The same as for a movement with stored counters.
    pub fn take(
        &mut self,
        rules: &LimitRules,
        rates: &ReferenceRates,
        request: &LimitRequest,
        personal: [&Personal; 2],
        receiver_balance: Option<Money>,
    ) -> Result<Verdict, PricingError> {
        let [source, receiver] = personal;
        let claims = rules.claims(request, rates, source, receiver)?;
        let mut judged = Vec::with_capacity(claims.len());
        for claim in &claims {
            let mut state = CounterState::default();
            if let Some(key) = &claim.counter {
                let held = self.0.entry(key.clone()).or_default();
                held.roll(key.period.rolling_millis(), request.at)?;
                state = held.state(claim);
                if let (Measure::Balance, Some(currency)) = (key.measure, key.currency) {
                    let balance = receiver_balance.unwrap_or(Money::new(currency, 0));
                    state.used = rates.value_in(balance, currency)?.minor_units();
                }
            }
            judged.push((claim, state));
        }
        let verdict = judge(request, &judged)?;
        if verdict == Verdict::default() {
            for claim in &claims {
                if let Some((key, held)) = claim
                    .counter
                    .as_ref()
                    .and_then(|key| Some((key, self.0.get_mut(key)?)))
                {
                    held.take(claim, key.period.rolling_millis().is_some(), request.at)?;
                }
            }
        }
        Ok(verdict)
    }
}
