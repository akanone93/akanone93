// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How data comes into the read models: events, the time up to which they are complete, the
//! rebuild from the owner modules and the comparison with them (RPT-005 to RPT-008).

use std::collections::BTreeMap;

use kit_db::{Cause, Context, Tx};
use kit_ids::{BusinessDate, Instant};
use kit_money::Money;
use serde_json::{Value, json};

use crate::cash::CASH;
use crate::model::hex;
use crate::queries as q;
use crate::runs::data_set;
use crate::{
    Alert, Applied, DataSet, Fact, Fault, ReportError, ReportModule, Residence, apply, totals,
};

/// The rows of the owner as the rebuild takes them. A row of another data set or day is a
/// fault of the owner and stops the rebuild.
fn given(set: &DataSet, day: &str, facts: &[Fact]) -> Result<Vec<Value>, Fault> {
    facts
        .iter()
        .map(|fact| {
            if fact.data_set != set.code || fact.business_date != day {
                return Err(Fault::Damaged("owner row"));
            }
            Ok(json!({
                "record_key": fact.record_key,
                "version": fact.version,
                "category": fact.category,
                "currency": fact.amount.map(|amount| amount.currency().code()),
                "amount": fact.amount.map(Money::minor_units),
                "party_id": fact.party_id.map(|party| party.to_string()),
                "detail": fact.detail,
            }))
        })
        .collect()
}

/// RPT-059: a customer without a confirmed declaration, or whose declarations do not name
/// the place that the other data show, is marked so.
fn declaration(day: &str, residence: &Residence) -> Fact {
    let declared = &residence.declared;
    let state = match &residence.place {
        _ if declared.is_empty() => "missing",
        Some(place) if !declared.contains(place) => "contradicts",
        _ => "declared",
    };
    let places = declared.join("_").to_ascii_lowercase();
    Fact {
        data_set: "tax_residence",
        record_key: format!(
            "{}:{day}:{}",
            residence.party_id,
            hex(residence.balance.currency().code().as_bytes())
        ),
        version: residence.version,
        business_date: day.to_owned(),
        category: state.to_owned(),
        amount: Some(residence.balance),
        party_id: Some(residence.party_id),
        detail: (!places.is_empty()).then_some(places),
    }
}

impl ReportModule {
    /// Puts one event into its read model and alerts where two events of one version
    /// disagree.
    ///
    /// # Errors
    /// A database error or a port that does not answer.
    pub async fn take(&self, context: &mut Context, fact: &Fact) -> Result<Applied, Fault> {
        let applied = apply(context, fact).await?;
        if applied == Applied::Conflict {
            let alert = Alert::EventConflict(fact.data_set.to_owned());
            self.outside.alerts.raise(alert).await?;
        }
        Ok(applied)
    }

    /// Notes that every event of a data set up to `as_of` has been taken. A time in the
    /// future is refused.
    ///
    /// # Errors
    /// A database error, or `WLT-2551` for a data set that events do not fill.
    pub async fn covered(
        &self,
        context: &mut Context,
        name: &str,
        as_of: Instant,
    ) -> Result<(), Fault> {
        let set = data_set(name)?;
        if set.financial || as_of.unix_millis() > self.now() {
            return Err(ReportError::DataNotCurrent.into());
        }
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.Covered"), |tx| {
                Box::pin(async move {
                    let params = (set.code, as_of.unix_millis(), false);
                    tx.run::<q::Cover>(params).await?;
                    Ok(())
                })
            })
            .await
    }

    /// Fills or rebuilds one day of a data set from its owner, while reports run. A
    /// financial data set takes closed days only.
    ///
    /// # Errors
    /// `WLT-2552` for an open day, a database error or a port that does not answer.
    pub async fn fill(
        &self,
        context: &mut Context,
        name: &str,
        day: BusinessDate,
    ) -> Result<(), Fault> {
        let set = data_set(name)?;
        if set.financial && !self.outside.books.closed(day, day).await? {
            return Err(ReportError::DayNotClosed.into());
        }
        // Taken before the owner is read: what an event writes later is not thrown out.
        let started = context
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move { Ok(rx.optional::<q::DbClock>(()).await?) })
            })
            .await?;
        let started = started.ok_or(Fault::Damaged("clock"))?.0;
        let read_at = self.now();
        if set.code == CASH {
            return self.fill_cash(context, set, day, started).await;
        }
        let day_text = day.to_string();
        let facts = if set.code == "tax_residence" {
            let found = self.outside.books.residence(day).await?;
            (found.into_iter())
                .map(|residence| declaration(&day_text, &residence))
                .collect()
        } else {
            self.outside.books.rows(set.code, day).await?
        };
        let rows = Value::Array(given(set, &day_text, &facts)?).to_string();
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.Fill"), |tx| {
                let (rows, day) = (rows.clone(), day_text.clone());
                Box::pin(async move { store(tx, set, &day, started, &rows, read_at).await })
            })
            .await
    }

    /// Compares counts and sums of one day with the owner and alerts on a difference.
    ///
    /// # Errors
    /// A database error or a port that does not answer.
    pub async fn compare(
        &self,
        context: &mut Context,
        name: &str,
        day: BusinessDate,
    ) -> Result<bool, Fault> {
        let set = data_set(name)?;
        let text = day.to_string();
        let own = totals(context, set.code, &text, &text).await?;
        let owner = self.outside.books.totals(set.code, day, day).await?;
        let keyed = |list: Vec<crate::Total>| {
            list.into_iter()
                .map(|t| ((t.category, t.currency), (t.minor_units, t.records)))
                .collect::<BTreeMap<_, _>>()
        };
        let same = own.is_some_and(|own| keyed(own) == keyed(owner));
        if !same {
            let alert = Alert::DataDiffers {
                data_set: set.code.to_owned(),
                day,
            };
            self.outside.alerts.raise(alert).await?;
        }
        Ok(same)
    }
}

pub(crate) async fn filled(
    tx: &mut Tx<'_>,
    set: &DataSet,
    day: &str,
    read_at: i64,
) -> Result<(), Fault> {
    tx.run::<q::MarkFilled>((set.code, day, read_at)).await?;
    tx.run::<q::Cover>((set.code, read_at, true)).await?;
    Ok(())
}

async fn store(
    tx: &mut Tx<'_>,
    set: &DataSet,
    day: &str,
    started: i64,
    rows: &str,
    read_at: i64,
) -> Result<(), Fault> {
    let params = (set.code, day, started, rows);
    tx.optional::<q::Rebuild>(params).await?;
    filled(tx, set, day, read_at).await
}
