// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The allowance for loan losses (LND-081): computed from all loans by class and currency;
//! only the change is booked, and a large one waits for two persons.

use std::collections::BTreeMap;
use std::sync::Arc;

use jiff::civil::Date;
use kit_contract::{Admitted, Code};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_money::{Currency, Money};

use crate::application::changed;
use crate::fault::Fault;
use crate::offer::date;
use crate::once::Once;
use crate::penalty::half_even;
use crate::product::Terms;
use crate::queries::{
    AllowanceState, Baseline, ClassSums, InsertAllowance, LatestAllowance, LockBorrower,
    ReadAllowance, ReleaseHeld, Supersede,
};
use crate::{
    GetAllowanceRequest, GetAllowanceResponse, LendingAllowanceLine, LendingModule,
    ReleaseAllowanceRequest, ReleaseAllowanceResponse, op,
};

const CLASSES: [&str; 5] = [
    "current",
    "late_1_30",
    "late_31_60",
    "late_61_90",
    "late_90_plus",
];

/// Class, allowance, change.
type Line = (String, i64, i64);

fn allowance(class: &str, base: i64, terms: &Terms) -> Result<i64, Fault> {
    let mut rates = CLASSES.iter().zip(terms.provision_rates);
    let (_, rate) = rates.find(|(c, _)| **c == class).ok_or(Fault::Damaged)?;
    let base = u128::try_from(base).map_err(|_| Fault::Damaged)?;
    let rate = u128::try_from(rate.parts()).map_err(|_| Fault::Damaged)?;
    half_even(base.checked_mul(rate).ok_or(Fault::Damaged)?)
}

fn read_lines(text: &str) -> Result<Vec<Line>, Fault> {
    serde_json::from_str(text).map_err(|_| Fault::Damaged)
}

/// One row for the currency and date, against the last change that is or will be booked.
async fn record(
    tx: &mut Tx<'_>,
    on: Date,
    currency: &str,
    bases: &BTreeMap<String, i64>,
    terms: &Terms,
) -> Result<(), Fault> {
    let latest = tx.optional::<LatestAllowance>((currency,)).await?;
    // A date at or before the last one adds nothing: a clock that goes back books nothing.
    if let Some((latest,)) = latest
        && date(&latest)? >= on
    {
        return Ok(());
    }
    let (before, old) = match tx.optional::<Baseline>((currency,)).await? {
        Some((total, lines)) => {
            let total: i64 = total.parse().map_err(|_| Fault::Damaged)?;
            (total, read_lines(&lines)?)
        }
        None => (0, Vec::new()),
    };
    let (mut total, mut lines) = (0_i64, Vec::<Line>::new());
    for class in CLASSES {
        let base = bases.get(class).copied().unwrap_or(0);
        let amount = allowance(class, base, terms)?;
        let was = old.iter().find(|l| l.0 == class).map_or(0, |l| l.1);
        total = total.checked_add(amount).ok_or(Fault::Damaged)?;
        if amount != 0 || was != 0 {
            lines.push((class.to_owned(), amount, amount.saturating_sub(was)));
        }
    }
    let change = total.saturating_sub(before);
    let review = i128::from(terms.provision_review.parts());
    let large = i128::from(change.unsigned_abs()).saturating_mul(1_000_000)
        > review.saturating_mul(i128::from(before));
    let state = match (change, large) {
        (0, _) => "booked",
        (_, true) => "held",
        (_, false) => "open",
    };
    tx.run::<Supersede>((currency,)).await?;
    let row = serde_json::json!({
        "business_date": on.to_string(), "currency": currency, "total": total,
        "change": change, "lines": lines, "state": state,
    });
    tx.run::<InsertAllowance>((&row.to_string(),)).await?;
    Ok(())
}

impl LendingModule {
    pub(crate) async fn allow(
        &self,
        ctx: &mut Context,
        on: Date,
        terms: &Arc<Terms>,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "lending.RunDayEnd",
            "allowance",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(Cause::operation("lending.RunDayEnd"), |tx| {
            let terms = Arc::clone(terms);
            Box::pin(async move {
                tx.optional::<LockBorrower>(("allowance",)).await?;
                let mut sums = BTreeMap::<String, BTreeMap<String, i64>>::new();
                for (currency, class, base) in tx.all::<ClassSums>(()).await? {
                    let held = sums.entry(currency).or_default().entry(class).or_insert(0);
                    *held = held.checked_add(base).ok_or(Fault::Damaged)?;
                }
                for (currency, bases) in &sums {
                    record(tx, on, currency, bases, &terms).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn allowance_of(
        &self,
        ctx: &mut Context,
        request: &GetAllowanceRequest,
    ) -> Result<GetAllowanceResponse, Fault> {
        let on = request.business_date.as_ref().map(ToString::to_string);
        let rows = ctx
            .read_boxed(|rx| {
                let on = on.clone().unwrap_or_default();
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ReadAllowance>((&on,)).await?) })
            })
            .await?;
        let mut lines = Vec::new();
        for (currency, stored) in rows {
            let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged)?;
            for (class, amount, change) in read_lines(&stored)? {
                lines.push(LendingAllowanceLine {
                    arrears_class: Code::parse(&class).map_err(|_| Fault::Damaged)?,
                    allowance: Money::new(currency, amount),
                    change: Money::new(currency, change),
                });
            }
        }
        Ok(GetAllowanceResponse {
            lines,
            as_of: self.outside.clock.now(),
        })
    }

    /// Releases exactly the held change that both persons named.
    pub(crate) async fn release(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReleaseAllowance>,
        request: &ReleaseAllowanceRequest,
        once: &Once,
    ) -> Result<ReleaseAllowanceResponse, Fault> {
        let refused = Fault::General(GeneralError::NotAllowed);
        let signed = admitted.evidence().signed().ok_or(refused)?;
        let first = signed.staff().to_string();
        let second = signed.second().map(|s| s.to_string());
        let second = second.filter(|second| *second != first);
        let second = second.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let on = request.business_date.to_string();
        let currency = request.change.currency().code().to_owned();
        let change = request.change.minor_units();
        self.boundaries.step_boundary(Boundary::new(
            "lending.ReleaseAllowance",
            "release",
            Moment::BeforeStoring,
        ));
        let made = (on, currency, change, first, second);
        let kept = ctx
            .transaction_boxed(Cause::operation("lending.ReleaseAllowance"), |tx| {
                let ((on, currency, change, first, second), once) = (made.clone(), once.clone());
                Box::pin(async move {
                    if let Some(answer) = once.first(tx).await? {
                        return Ok::<_, Fault>(Some(answer));
                    }
                    let params = (&*on, &*currency, change, &*first, &*second);
                    if tx.run::<ReleaseHeld>(params).await? != 1 {
                        // Released by this person before.
                        let done = (&*on, &*currency, change, &*first);
                        tx.optional::<AllowanceState>(done)
                            .await?
                            .ok_or_else(changed)?;
                    }
                    Ok(None)
                })
            })
            .await?;
        if let Some(answer) = kept {
            return Ok(answer);
        }
        // Booked now where `movement` answers; the answer says only what has happened.
        self.post_allowance(ctx).await?;
        self.boundaries.step_boundary(Boundary::new(
            "lending.ReleaseAllowance",
            "keep",
            Moment::BeforeStoring,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("lending.ReleaseAllowance"), |tx| {
                let ((on, currency, change, first, _), once) = (made.clone(), once.clone());
                Box::pin(async move {
                    if let Some(answer) = once.first(tx).await? {
                        return Ok::<_, Fault>(answer);
                    }
                    let done = (&*on, &*currency, change, &*first);
                    let state = tx.optional::<AllowanceState>(done).await?;
                    let booked = state.is_some_and(|(state,)| state == "booked");
                    let answer = ReleaseAllowanceResponse { booked };
                    once.keep(tx, &answer).await?;
                    Ok(answer)
                })
            })
            .await?;
        Ok(answer)
    }
}
