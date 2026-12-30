// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The yearly statement of all fees, taxes and interest for each customer (RPT-062).

use std::collections::BTreeMap;

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{BusinessDate, PartyId};
use kit_money::{Currency, Money};

use crate::queries as q;
use crate::{Alert, Fault, ReportError, ReportModule, Total, YearlyStatement, totals};

const CHARGES: &str = "customer_charges";
/// Statements of one pass at most, in hundreds. The next pass goes on.
const MOST_BATCHES: u32 = 50;
/// More lines than this in one batch are not taken: a statement is whole or does not leave.
const MOST_LINES: usize = 10_000;

fn sums(list: Vec<Total>) -> BTreeMap<(String, Option<String>), (Option<i64>, i64)> {
    list.into_iter()
        .map(|t| ((t.category, t.currency), (t.minor_units, t.records)))
        .collect()
}

fn statements(
    year: i32,
    rows: Vec<(String, String, String, i64)>,
) -> Result<Vec<YearlyStatement>, Fault> {
    let mut found: BTreeMap<String, Vec<(String, Money)>> = BTreeMap::new();
    for (party, service, currency, units) in rows {
        let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
        let line = (service, Money::new(currency, units));
        found.entry(party).or_default().push(line);
    }
    let statement = |(party, lines): (String, _)| {
        Ok(YearlyStatement {
            party_id: PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?,
            year,
            lines,
        })
    };
    found.into_iter().map(statement).collect()
}

impl ReportModule {
    /// Once a year is closed, every customer with a charge or interest in it gets one statement.
    /// None leaves while the sums of all customers differ from what the ledger states for the
    /// year. Returns how many left.
    ///
    /// # Errors
    /// `WLT-2552` if the sums differ, a database error or a port that does not answer. What has
    /// left is not sent again.
    pub async fn yearly_statements(&self, context: &mut Context) -> Result<u64, Fault> {
        if !self.settings().yearly_statement {
            return Ok(0);
        }
        let ready = context
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move { Ok(rx.optional::<q::YearlyReady>(()).await?) })
            })
            .await?;
        let Some((Some(year), Some(first))) = ready else {
            return Ok(0);
        };
        let (mut sent, mut agreed) = (0_u64, false);
        for _ in 0..MOST_BATCHES {
            let rows = context
                .read_boxed::<_, Fault, _>(|rx| {
                    Box::pin(async move { Ok(rx.all::<q::YearlyLines>((year,)).await?) })
                })
                .await?;
            if rows.is_empty() {
                break;
            }
            if rows.len() > MOST_LINES {
                return Err(Fault::Damaged("statement"));
            }
            if !agreed {
                self.year_agrees(context, year, &first).await?;
                agreed = true;
            }
            let batch = statements(year, rows)?;
            sent = sent.saturating_add(self.send_batch(context, year, &batch).await?);
        }
        Ok(sent)
    }

    /// The sums of all customers are those that the ledger itself states for the same days.
    async fn year_agrees(
        &self,
        context: &mut Context,
        year: i32,
        first: &str,
    ) -> Result<(), Fault> {
        let last = format!("{year:04}-12-31");
        let day = |text: &str| BusinessDate::parse(text).map_err(|_| Fault::Damaged("day"));
        let (from, to) = (day(first)?, day(&last)?);
        let own = totals(context, CHARGES, first, &last).await?;
        let ledger = self.outside.books.totals(CHARGES, from, to).await?;
        if own.is_some_and(|own| sums(own) == sums(ledger)) {
            return Ok(());
        }
        let alert = Alert::DataDiffers {
            data_set: CHARGES.to_owned(),
            day: to,
        };
        self.outside.alerts.raise(alert).await?;
        Err(ReportError::DataNotCurrent.into())
    }

    /// Sends one batch and notes what was taken, also if a later one of it was not.
    async fn send_batch(
        &self,
        context: &mut Context,
        year: i32,
        batch: &[YearlyStatement],
    ) -> Result<u64, Fault> {
        let (mut taken, mut outcome) = (Vec::new(), Ok(()));
        for statement in batch {
            let boundary = Boundary::new("report.YearlySent", "send", Moment::BeforeSending);
            self.boundaries.step_boundary(boundary);
            outcome = self.outside.statements.send(statement).await;
            if outcome.is_err() {
                break;
            }
            taken.push(statement.party_id.to_string());
        }
        let boundary = Boundary::new("report.YearlySent", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let sent = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.YearlySent"), |tx| {
                let taken = taken.clone();
                Box::pin(async move { Ok(tx.run::<q::YearlySent>((&taken, year)).await?) })
            })
            .await?;
        outcome?;
        Ok(sent)
    }
}
