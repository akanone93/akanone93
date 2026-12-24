// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Short ways to run operations in transactions of their own.

use std::sync::Arc;

use kit_db::{Cause, Context, Tx};
use kit_ids::{FixedClock, MovementId};
use kit_money::Money;
use pricing_limits::{
    LimitRequest, LimitRules, PricingError, PricingLimits, ReferenceRates, Reserved, Verdict,
};

use crate::support::at;

pub(crate) const NOON: &str = "2027-01-10T12:00:00.000Z";

pub(crate) fn module(time: &str) -> PricingLimits {
    PricingLimits::new(Arc::new(FixedClock::new(at(time))))
}

pub(crate) fn movement_id(number: u8) -> MovementId {
    let mut bytes = [number; 16];
    // Version 7 and the variant of the standard.
    bytes[6] = 0x70;
    bytes[8] = 0x80;
    MovementId::from_bytes(bytes).unwrap()
}

/// Reserves a movement in one transaction.
pub(crate) async fn reserve(
    context: &mut Context,
    rules: &LimitRules,
    request: &LimitRequest,
    movement: MovementId,
    balance: Option<Money>,
) -> Result<Reserved, PricingError> {
    let (module, rates) = (&module(NOON), &ReferenceRates::default());
    let cause = Cause::operation("pricing.ReserveLimits");
    context
        .transaction_boxed(cause, |tx: &mut Tx<'_>| {
            Box::pin(async move {
                let locked = module
                    .lock_limits(tx, rules, rates, request.clone())
                    .await?;
                module
                    .reserve_limits(tx, rates, locked, movement, balance)
                    .await
            })
        })
        .await
}

/// What a planned movement would be told now.
pub(crate) async fn check(
    context: &mut Context,
    rules: &LimitRules,
    request: &LimitRequest,
    balance: Option<Money>,
) -> Verdict {
    let (module, rates) = (&module(NOON), &ReferenceRates::default());
    let cause = Cause::operation("pricing.CheckLimits");
    let answer: Result<Verdict, PricingError> = context
        .transaction_boxed(cause, |tx: &mut Tx<'_>| {
            Box::pin(module.check_limits(tx, rules, rates, request, balance))
        })
        .await;
    answer.unwrap()
}

/// The step at the end of a movement.
#[derive(Clone, Copy)]
pub(crate) enum Step {
    Confirm,
    Release,
    Return,
}

pub(crate) async fn settle(
    context: &mut Context,
    movement: MovementId,
    step: Step,
) -> Result<(), PricingError> {
    let module = &module(NOON);
    context
        .transaction_boxed(
            Cause::operation("pricing.SettleLimits"),
            |tx: &mut Tx<'_>| {
                Box::pin(async move {
                    match step {
                        Step::Confirm => module.confirm_limits(tx, movement).await,
                        Step::Release => module.release_limits(tx, movement).await,
                        Step::Return => module.return_limits(tx, movement).await,
                    }
                })
            },
        )
        .await
}
