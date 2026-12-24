// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The read models: filled by events, read with totals per currency.

use kit_db::{Cause, Context, DbError};
use kit_ids::Instant;
use kit_money::Currency;

use crate::catalogue::DATA_SETS;
use crate::queries::{ApplyFact, Totals};
use crate::{ReportError, ReportKind};

/// The newest state of one thing of an owner module, as its event tells it.
#[derive(Clone, Debug)]
pub struct Fact {
    /// Data set.
    pub data_set: &'static str,
    /// ID of the thing in its owner module.
    pub record_key: String,
    /// Sequence of the event for this thing; a higher one is newer.
    pub version: i64,
    /// Business day, `YYYY-MM-DD`.
    pub business_date: String,
    /// Movement type or account code.
    pub category: String,
    /// Currency of the amount.
    pub currency: Currency,
    /// Amount in minor units.
    pub minor_units: i64,
}

/// What an event did to the read model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
    /// The record is now as the event says.
    Applied,
    /// The event came before or is older: nothing changed.
    Old,
    /// The same version was seen with other content: nothing changed, somebody must look.
    Conflict,
}

/// One total.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Total {
    /// Movement type or account code.
    pub category: String,
    /// Currency code.
    pub currency: String,
    /// Sum in minor units.
    pub minor_units: i64,
    /// Number of records.
    pub records: i64,
}

/// Puts one event into its read model (RPT-007).
///
/// # Errors
/// A database error, also for a data set that does not exist or a value out of shape.
pub async fn apply(context: &mut Context, fact: &Fact) -> Result<Applied, DbError> {
    let word = context
        .transaction_boxed::<_, DbError, _>(Cause::operation("report.ApplyEvent"), |tx| {
            let fact = fact.clone();
            Box::pin(async move {
                let params = (
                    fact.data_set,
                    fact.record_key.as_str(),
                    fact.version,
                    fact.business_date.as_str(),
                    fact.category.as_str(),
                    fact.currency.code(),
                    fact.minor_units,
                );
                tx.optional::<ApplyFact>(params).await
            })
        })
        .await?;
    Ok(match word.as_ref().map(|row| row.0.as_str()) {
        Some("applied") => Applied::Applied,
        Some("old") => Applied::Old,
        // An answer that is not known is not taken for success.
        _ => Applied::Conflict,
    })
}

/// The most groups of one read; the query asks for one more to see that there are more.
const MOST_TOTALS: usize = 1000;

/// The totals of a data set for the days from `from` to `to`; nothing for a data set that is
/// not known and for more groups than can be given whole, which is never shown as zero.
///
/// # Errors
/// A database error, also for a sum that does not fit.
pub async fn totals(
    context: &mut Context,
    data_set: &str,
    from: &str,
    to: &str,
) -> Result<Option<Vec<Total>>, DbError> {
    if !DATA_SETS.iter().any(|set| set.code == data_set) {
        return Ok(None);
    }
    let (data_set, from, to) = (data_set.to_owned(), from.to_owned(), to.to_owned());
    let rows = context
        .read_boxed::<_, DbError, _>(|rx| {
            let (data_set, from, to) = (data_set.clone(), from.clone(), to.clone());
            Box::pin(async move { rx.all::<Totals>((&data_set, &from, &to)).await })
        })
        .await?;
    let whole = rows.len() <= MOST_TOTALS;
    let total = |(category, currency, minor_units, records)| Total {
        category,
        currency,
        minor_units,
        records,
    };
    Ok(whole.then(|| rows.into_iter().map(total).collect()))
}

/// The age of the data in seconds, shown on the report; a financial or regulatory report on
/// data older than the limit is refused (RPT-006).
///
/// # Errors
/// `WLT-2551` if the data is too old, is from the future or was never filled.
pub fn age(
    kind: ReportKind,
    as_of: Option<Instant>,
    now: Instant,
    limit_seconds: u64,
) -> Result<u64, ReportError> {
    let millis = as_of.and_then(|as_of| now.unix_millis().checked_sub(as_of.unix_millis()));
    let seconds = millis.and_then(|millis| u64::try_from(millis).ok());
    let seconds = seconds.map(|millis| millis / 1000);
    let strict = matches!(kind, ReportKind::Financial | ReportKind::Regulatory);
    match seconds {
        Some(age) if !strict || age <= limit_seconds => Ok(age),
        _ => Err(ReportError::DataNotCurrent),
    }
}
