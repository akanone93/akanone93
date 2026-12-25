// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Limits along the life of a movement: check, reserve, confirm, release and return.

use std::collections::BTreeMap;

use kit_db::{RowId, Tx};
use kit_ids::{Instant, MovementId};
use kit_money::{Currency, Money};

use super::{PricingLimits, broken, row, stored_instant};
use crate::Code;
use crate::claim::{Claim, CounterKey};
use crate::error::PricingError;
use crate::judge::{CounterState, Verdict, judge};
use crate::limit::{Effect, Measure, Scope};
use crate::limit_rules::{LimitRules, ReferenceRates};
use crate::queries::{
    AddEntries, AddReservation, CountersOfMovement, FindCounters, FindReservation, KeyColumns,
    LockCounters, OpenCounters, ReadCounters, SettleReservation,
};
use crate::request::LimitRequest;

/// The code of the register for "no currency".
const NO_CURRENCY: &str = "XXX";

/// The event `pricing.limitReached`: a limit refused or asked for more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitReached {
    /// The name of the limit.
    pub limit: Code,
    /// The kind of its counter; never whose counter it is.
    pub scope: Scope,
    /// The type of the movement.
    pub movement_type: Code,
}

impl Verdict {
    /// The events that this answer causes.
    #[must_use]
    pub fn events(&self, movement_type: &Code) -> Vec<LimitReached> {
        let refused = self
            .refusal
            .iter()
            .map(|refusal| (&refusal.limit, refusal.scope));
        let asked = self
            .demands
            .iter()
            .map(|demand| (&demand.limit, demand.scope));
        let event = |(limit, scope): (&Code, _)| LimitReached {
            limit: limit.clone(),
            scope,
            movement_type: movement_type.clone(),
        };
        refused.chain(asked).map(event).collect()
    }
}

/// The counters of a movement, locked in one transaction. The balance of the receiver has to be
/// read after this value was made: only then it cannot change before the reservation.
#[derive(Debug)]
pub struct LockedLimits {
    cause: RowId,
    request: LimitRequest,
    claims: Vec<Claim>,
    ids: Vec<Option<RowId>>,
}

impl LockedLimits {
    /// Whether the balance of the receiver is needed.
    #[must_use]
    pub fn needs_balance(&self) -> bool {
        self.claims.iter().any(Claim::is_on_balance)
    }
}

/// The answer to a reservation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reserved {
    /// The movement has taken its part of every counter.
    Yes,
    /// Nothing was reserved: a limit refuses, or asks for more than there is.
    No(Verdict),
}

fn currency_text(currency: Option<Currency>) -> &'static str {
    currency.map_or(NO_CURRENCY, Currency::code)
}

impl CounterKey {
    fn ends_millis(&self) -> i64 {
        self.ends.map_or(i64::MAX, Instant::unix_millis)
    }
}

/// Runs a query with the names of counters as columns.
macro_rules! with_columns {
    ($keys:expr, |$columns:ident| $run:expr) => {{
        let keys: &[&CounterKey] = $keys;
        let text = |part: fn(&CounterKey) -> &str| -> Vec<&str> {
            keys.iter().map(|key| part(key)).collect()
        };
        let limits = text(|key| key.limit.as_str());
        let scopes = text(|key| key.scope.as_str());
        let values = text(|key| key.value.as_str());
        let measures = text(|key| key.measure.as_str());
        let currencies = text(|key| currency_text(key.currency));
        let periods = text(|key| key.period.as_str());
        let ends: Vec<i64> = keys.iter().map(|key| key.ends_millis()).collect();
        let $columns: KeyColumns<'_> = (
            &limits,
            &scopes,
            &values,
            &measures,
            &currencies,
            &periods,
            &ends,
        );
        $run
    }};
}

impl Claim {
    fn is_on_balance(&self) -> bool {
        self.counter
            .as_ref()
            .is_some_and(|counter| counter.measure == Measure::Balance)
    }

    /// The largest value that the counter may reach with this movement. A limit that asks for
    /// more than a refusal is no bound any more once its demand is fulfilled.
    fn maximum(&self) -> Option<i64> {
        let refusing = self
            .checks
            .iter()
            .filter(|check| check.effect == Effect::Refuse);
        refusing.filter_map(|check| check.maximum).min()
    }
}

/// The keys of the counters by their place among the claims.
pub(super) async fn find_ids(
    tx: &mut Tx<'_>,
    claims: &[Claim],
) -> Result<Vec<Option<RowId>>, PricingError> {
    let (places, keys): (Vec<usize>, Vec<&CounterKey>) = claims
        .iter()
        .enumerate()
        .filter_map(|(place, claim)| claim.counter.as_ref().map(|key| (place, key)))
        .unzip();
    let mut ids = vec![None; claims.len()];
    if keys.is_empty() {
        return Ok(ids);
    }
    let found = with_columns!(&keys, |columns| tx.all::<FindCounters>(columns).await)?;
    for (ordinal, id) in found {
        let place = usize::try_from(ordinal)
            .ok()
            .and_then(|ordinal| ordinal.checked_sub(1));
        let slot = place
            .and_then(|place| places.get(place))
            .and_then(|place| ids.get_mut(*place));
        *slot.ok_or_else(|| broken("FindCounters"))? = Some(id);
    }
    Ok(ids)
}

/// What each claim's counter holds. A counter that does not exist holds nothing.
pub(super) async fn read_states(
    tx: &mut Tx<'_>,
    claims: &[Claim],
    ids: &[Option<RowId>],
    at: Instant,
    balance: Option<Money>,
) -> Result<Vec<CounterState>, PricingError> {
    let (known, receivers): (Vec<RowId>, Vec<Option<&str>>) = claims
        .iter()
        .zip(ids)
        .filter_map(|(claim, id)| Some(((*id)?, claim.receiver.as_ref().map(Code::as_str))))
        .unzip();
    let mut found = BTreeMap::new();
    if !known.is_empty() {
        for (id, used, reserved, oldest, knows_receiver) in tx
            .all::<ReadCounters>((&known, &receivers, at.unix_millis()))
            .await?
        {
            let oldest = oldest.map(stored_instant).transpose()?;
            found.insert(
                id,
                CounterState {
                    used,
                    reserved,
                    oldest,
                    knows_receiver,
                },
            );
        }
    }
    claims
        .iter()
        .zip(ids)
        .map(|(claim, id)| {
            let state = id
                .and_then(|id| found.get(&id).copied())
                .unwrap_or_default();
            if !claim.is_on_balance() {
                return Ok(state);
            }
            let field = "receiver_balance";
            let balance = balance.ok_or(PricingError::Request { field })?;
            Ok(CounterState {
                used: balance.minor_units(),
                ..state
            })
        })
        .collect()
}

/// The balance in the currency of the limits on it. All such limits of one wallet have one.
pub(super) fn balance_for(
    claims: &[Claim],
    rates: &ReferenceRates,
    balance: Option<Money>,
) -> Result<Option<Money>, PricingError> {
    let mut currencies = claims
        .iter()
        .filter(|claim| claim.is_on_balance())
        .filter_map(|claim| claim.counter.as_ref()?.currency);
    let Some((balance, currency)) = balance.zip(currencies.next()) else {
        return Ok(balance);
    };
    if currencies.any(|other| other != currency) {
        return Err(PricingError::Request {
            field: "receiver_balance",
        });
    }
    rates.value_in(balance, currency).map(Some)
}

impl PricingLimits {
    /// `pricing.CheckLimits`: what limits say about a planned movement. Nothing is reserved, so
    /// the answer can be another one when the movement is submitted.
    ///
    /// # Errors
    /// `Request` for a missing fact; `RateNotAvailable` without a reference rate.
    pub async fn check_limits(
        &self,
        tx: &mut Tx<'_>,
        rules: &LimitRules,
        rates: &ReferenceRates,
        request: &LimitRequest,
        receiver_balance: Option<Money>,
    ) -> Result<Verdict, PricingError> {
        let claims = self.claims(tx, rules, rates, request).await?;
        let ids = find_ids(tx, &claims).await?;
        let balance = balance_for(&claims, rates, receiver_balance)?;
        let states = read_states(tx, &claims, &ids, request.at, balance).await?;
        let judged: Vec<(&Claim, CounterState)> = claims.iter().zip(states).collect();
        judge(request, &judged)
    }

    /// The claims of a movement with what each side has set for itself or was granted.
    pub(super) async fn claims(
        &self,
        tx: &mut Tx<'_>,
        rules: &LimitRules,
        rates: &ReferenceRates,
        request: &LimitRequest,
    ) -> Result<Vec<Claim>, PricingError> {
        let source = Self::personal(tx, rules, request.source.as_ref(), request.at).await?;
        let receiver = Self::personal(tx, rules, request.receiver.as_ref(), request.at).await?;
        rules.claims(request, rates, &source, &receiver)
    }

    /// The first half of `pricing.ReserveLimits`: locks every counter that the movement needs.
    /// From here to the end of the transaction no other movement can take from them.
    ///
    /// # Errors
    /// `Request` for a missing fact; `RateNotAvailable` without a reference rate.
    pub async fn lock_limits(
        &self,
        tx: &mut Tx<'_>,
        rules: &LimitRules,
        rates: &ReferenceRates,
        request: LimitRequest,
    ) -> Result<LockedLimits, PricingError> {
        let claims = self.claims(tx, rules, rates, &request).await?;
        let keys: Vec<&CounterKey> = claims
            .iter()
            .filter_map(|claim| claim.counter.as_ref())
            .collect();
        if !keys.is_empty() {
            with_columns!(&keys, |columns| tx.run::<OpenCounters>(columns).await)?;
        }
        let ids = find_ids(tx, &claims).await?;
        let mut locks: Vec<RowId> = ids.iter().copied().flatten().collect();
        locks.sort_unstable();
        if locks.len() != keys.len() || tx.lock::<LockCounters>(&locks).await?.len() != locks.len()
        {
            return Err(broken("LockCounters"));
        }
        Ok(LockedLimits {
            cause: tx.cause(),
            request,
            claims,
            ids,
        })
    }

    /// The second half of `pricing.ReserveLimits`: judges every limit and takes the movement
    /// from every counter, or takes nothing. The same movement can be reserved again and gets
    /// the same answer.
    ///
    /// # Errors
    /// `ChangedMeanwhile` for a movement with other content or one that is settled already, and
    /// for a value that was locked in another transaction.
    pub async fn reserve_limits(
        &self,
        tx: &mut Tx<'_>,
        rates: &ReferenceRates,
        locked: LockedLimits,
        movement: MovementId,
        receiver_balance: Option<Money>,
    ) -> Result<Reserved, PricingError> {
        let LockedLimits {
            cause,
            request,
            claims,
            ids,
        } = locked;
        if cause != tx.cause() {
            return Err(PricingError::ChangedMeanwhile);
        }
        if let Some(known) = tx.optional::<FindReservation>((row(movement),)).await? {
            return repeated(&request, &known);
        }
        let balance = balance_for(&claims, rates, receiver_balance)?;
        let states = read_states(tx, &claims, &ids, request.at, balance).await?;
        let judged: Vec<(&Claim, CounterState)> = claims.iter().zip(states).collect();
        let verdict = judge(&request, &judged)?;
        if verdict != Verdict::default() {
            return Ok(Reserved::No(verdict));
        }
        let (sent, received) = (request.sent, request.received);
        let added = tx
            .run::<AddReservation>((
                row(movement),
                request.movement_type.as_str(),
                sent.minor_units(),
                sent.currency().code(),
                received.minor_units(),
                received.currency().code(),
                request.at.unix_millis(),
            ))
            .await?;
        if added == 0 {
            let known = tx.optional::<FindReservation>((row(movement),)).await?;
            return repeated(&request, &known.ok_or(PricingError::ChangedMeanwhile)?);
        }
        add_entries(tx, &claims, &ids, movement, request.at, balance).await?;
        Ok(Reserved::Yes)
    }

    /// `pricing.ConfirmLimits`: the movement is complete; what was reserved is used. Belongs in
    /// the transaction that completes the movement.
    ///
    /// # Errors
    /// `NotFound` without a reservation; `ChangedMeanwhile` if it was released.
    pub async fn confirm_limits(
        &self,
        tx: &mut Tx<'_>,
        movement: MovementId,
    ) -> Result<(), PricingError> {
        settle(tx, movement, "reserved", "confirmed").await
    }

    /// `pricing.ReleaseLimits` for a movement that did not complete: what was reserved is free
    /// again. Belongs in the transaction that ends the movement.
    ///
    /// # Errors
    /// `NotFound` without a reservation; `ChangedMeanwhile` if it was confirmed.
    pub async fn release_limits(
        &self,
        tx: &mut Tx<'_>,
        movement: MovementId,
    ) -> Result<(), PricingError> {
        settle(tx, movement, "reserved", "released").await
    }

    /// `pricing.ReleaseLimits` for a movement that was reversed or returned as a whole: each
    /// counter whose period still runs is freed, unless its limit says otherwise.
    ///
    /// # Errors
    /// `NotFound` without a reservation; `ChangedMeanwhile` if it was never confirmed.
    pub async fn return_limits(
        &self,
        tx: &mut Tx<'_>,
        movement: MovementId,
    ) -> Result<(), PricingError> {
        settle(tx, movement, "confirmed", "returned").await
    }
}

type StoredReservation = (String, i64, String, i64, String, i64, String);

fn repeated(request: &LimitRequest, known: &StoredReservation) -> Result<Reserved, PricingError> {
    let (movement_type, sent, sent_in, received, received_in, at, state) = known;
    let is_same = request.movement_type.as_str() == movement_type
        && (request.sent.minor_units(), request.sent.currency().code()) == (*sent, sent_in)
        && (
            request.received.minor_units(),
            request.received.currency().code(),
        ) == (*received, received_in)
        && request.at.unix_millis() == *at
        && state == "reserved";
    if is_same {
        Ok(Reserved::Yes)
    } else {
        Err(PricingError::ChangedMeanwhile)
    }
}

async fn add_entries(
    tx: &mut Tx<'_>,
    claims: &[Claim],
    ids: &[Option<RowId>],
    movement: MovementId,
    at: Instant,
    balance: Option<Money>,
) -> Result<(), PricingError> {
    let taken: Vec<(&Claim, RowId)> = claims
        .iter()
        .zip(ids)
        .filter_map(|(claim, id)| Some((claim, (*id)?)))
        .collect();
    if taken.is_empty() {
        return Ok(());
    }
    let keys: Vec<RowId> = taken.iter().map(|(_, id)| *id).collect();
    let values: Vec<i64> = taken
        .iter()
        .map(|(claim, _)| {
            if claim.receiver.is_some() {
                1
            } else {
                claim.value
            }
        })
        .collect();
    let maximums: Vec<Option<i64>> = taken.iter().map(|(claim, _)| claim.maximum()).collect();
    let balances: Vec<Option<i64>> = taken
        .iter()
        .map(|(claim, _)| {
            balance
                .filter(|_| claim.is_on_balance())
                .map(Money::minor_units)
        })
        .collect();
    let receivers: Vec<Option<&str>> = taken
        .iter()
        .map(|(claim, _)| claim.receiver.as_ref().map(Code::as_str))
        .collect();
    let frees: Vec<bool> = taken.iter().map(|(claim, _)| claim.frees).collect();
    tx.run::<AddEntries>((
        row(movement),
        &keys,
        &values,
        &maximums,
        &balances,
        &receivers,
        &frees,
        at.unix_millis(),
    ))
    .await?;
    Ok(())
}

/// Moves a reservation on. A repeat of the same step changes nothing and succeeds.
async fn settle(
    tx: &mut Tx<'_>,
    movement: MovementId,
    from: &str,
    to: &str,
) -> Result<(), PricingError> {
    let counters = tx.all::<CountersOfMovement>((row(movement),)).await?;
    let counters: Vec<RowId> = counters.into_iter().map(|(id,)| id).collect();
    if !counters.is_empty() {
        tx.lock::<LockCounters>(&counters).await?;
    }
    if tx
        .run::<SettleReservation>((row(movement), from, to))
        .await?
        == 1
    {
        return Ok(());
    }
    match tx.optional::<FindReservation>((row(movement),)).await? {
        None => Err(PricingError::NotFound),
        Some((.., state)) if state == to => Ok(()),
        Some(_) => Err(PricingError::ChangedMeanwhile),
    }
}
