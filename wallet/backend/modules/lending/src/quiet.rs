// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The loans of a day-end to which nothing happens but that interest is counted and a day
//! passes: most of them. Those of a page are written together, the others follow one by one in
//! the same transaction (LND-121).

use std::sync::Arc;

use jiff::civil::Date;
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use serde::Serialize;

use crate::arrears::{Reached, reached, standing, tell_due};
use crate::day_end::day_work;
use crate::fault::Fault;
use crate::loan::Loan;
use crate::offer::date;
use crate::penalty::charge;
use crate::product::Terms;
use crate::queries::{InsertAccruals, InsertReminders, LockBorrowers, MarkDays, ReadLoan};
use crate::repayment::rate_of;
use crate::{LendingError, LendingModule, LendingProductKind};

/// How many borrowers wait at most for one transaction of a run.
const PAGE: usize = 50;

/// What a quiet day writes for one loan.
#[derive(Serialize)]
struct Row<'a> {
    id: &'a str,
    /// The interest counted, where any is counted by day.
    fraction: Option<String>,
    days: i32,
    class: &'static str,
    anchor: Option<String>,
    step: Option<i32>,
}

/// Whether the loan still waits for this date.
pub(crate) fn waits(loan: &Loan, on: Date) -> Result<bool, Fault> {
    let done = loan.day_done.as_deref().map(date).transpose()?;
    let running = matches!(loan.state.as_str(), "active" | "overdue" | "restructured");
    Ok(running && done.is_none_or(|done| done < on))
}

/// The row of a loan whose day is quiet; nothing where anything is charged, falls due or
/// changes its state.
fn quiet<'a>(
    loan: &'a Loan,
    on: Date,
    terms: &Terms,
) -> Result<Option<(Row<'a>, Option<Reached>)>, Fault> {
    let product = terms.version(&loan.product_code, loan.product_version);
    let product = product.ok_or(LendingError::ProductNotAvailable)?;
    if product.kind == LendingProductKind::MerchantAdvance {
        return Ok(None);
    }
    let rate = rate_of(product);
    let steps = crate::accrual::accrue(loan, rate, on, false)?;
    if steps.len() > 1
        || steps
            .iter()
            .any(|s| s.closes || s.posted != 0 || s.costs != 0)
    {
        return Ok(None);
    }
    let mut after = loan.clone();
    let mut fraction = None;
    if let Some(step) = steps.first() {
        after.accrued_to = Some(on.to_string());
        after.period_fraction = step.fraction.to_string();
        fraction = Some(after.period_fraction.clone());
    }
    let next = on.tomorrow().map_err(|_| Fault::Damaged)?;
    let stands = standing(&after, next)?;
    if charge(&after, rate.1, on)?.is_some() || stands.state.is_some() || stands.worse {
        return Ok(None);
    }
    let reached = reached(&after, next, terms)?;
    let row = Row {
        id: &loan.id,
        fraction,
        days: stands.days,
        class: stands.class,
        anchor: reached.as_ref().map(|r| r.anchor.to_string()),
        step: reached.as_ref().map(|r| r.step),
    };
    Ok(Some((row, reached)))
}

/// Takes every loan of a page through the day; how many.
async fn write_page(
    tx: &mut Tx<'_>,
    ids: &[String],
    on: Date,
    terms: &Terms,
) -> Result<u32, Fault> {
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    tx.optional::<LockBorrowers>((&ids,)).await?;
    // Read again under the locks: what counts is what stands now.
    let mut loans = Vec::new();
    for (text,) in tx.all::<ReadLoan>((&ids,)).await? {
        let loan: Loan = serde_json::from_str(&text).map_err(|_| Fault::Damaged)?;
        if waits(&loan, on)? {
            loans.push(loan);
        }
    }
    let (mut rows, mut told, mut others) = (Vec::new(), Vec::new(), Vec::new());
    for loan in &loans {
        match quiet(loan, on, terms)? {
            Some((row, reached)) => {
                rows.push(row);
                told.extend(reached.map(|reached| (loan, reached)));
            }
            None => others.push(loan.clone()),
        }
    }
    if !rows.is_empty() {
        write_rows(tx, &rows, &told, on).await?;
    }
    for loan in others {
        day_work(tx, loan, on, terms).await?;
    }
    u32::try_from(loans.len()).map_err(|_| Fault::Damaged)
}

/// Writes the quiet loans.
async fn write_rows(
    tx: &mut Tx<'_>,
    rows: &[Row<'_>],
    told: &[(&Loan, Reached)],
    on: Date,
) -> Result<(), Fault> {
    let (text, day) = (serde_json::to_string(rows), on.to_string());
    let text = text.map_err(|_| Fault::Damaged)?;
    tx.run::<InsertAccruals>((&text, &day)).await?;
    let new = tx.all::<InsertReminders>((&text,)).await?;
    for (loan, reached) in told {
        if new.iter().any(|(id,)| *id == loan.id) {
            tell_due(tx, loan, reached).await?;
        }
    }
    let marked = tx.run::<MarkDays>((&text, &day)).await?;
    if usize::try_from(marked).is_ok_and(|marked| marked == rows.len()) {
        return Ok(());
    }
    Err(Fault::Damaged)
}

impl LendingModule {
    /// Takes loans through the day, a page in one transaction and several pages at once: how
    /// many, and those that are left to do alone. Where one loan cannot be handled these are
    /// all of its page, so that it holds back no other.
    pub(crate) async fn day_of_pages(
        &self,
        ctx: &mut Context,
        ids: &[String],
        on: Date,
        terms: &Arc<Terms>,
    ) -> (u32, Vec<String>) {
        self.boundaries.step_boundary(Boundary::new(
            "lending.RunDayEnd",
            "page",
            Moment::BeforeStoring,
        ));
        let pages: Vec<Arc<Vec<String>>> = ids.chunks(PAGE).map(|p| Arc::new(p.to_vec())).collect();
        let ended = ctx
            .transactions_boxed(
                Cause::operation("lending.RunDayEnd"),
                pages.clone(),
                |tx, page| {
                    let terms = Arc::clone(terms);
                    Box::pin(async move { write_page(tx, &page, on, &terms).await })
                },
            )
            .await;
        let (mut count, mut alone) = (0_u32, Vec::new());
        for (page, done) in pages.iter().zip(ended) {
            match done {
                Ok(loans) => count = count.saturating_add(loans),
                Err(_) => alone.extend(page.iter().cloned()),
            }
        }
        (count, alone)
    }
}
