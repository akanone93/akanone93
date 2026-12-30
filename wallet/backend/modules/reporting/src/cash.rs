// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The report of cash above the thresholds of the pack, which is prepared by itself after each
//! closed day (RPT-061), so that it can leave in time for `aml.cashReportDays`.

use kit_contract::Code;
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{BusinessDate, Instant, ReportId};

use crate::intake::filled;
use crate::model::invalid;
use crate::queries as q;
use crate::{CashReport, DataSet, Fault, ReportFormat, ReportModule, RequestReportRequest};

/// The data set, the definition and the obligation of this report.
pub(crate) const CASH: &str = "cash_transactions";

const DAY_MILLIS: i64 = 86_400_000;

/// When the report of a day is due: at the first moment of the last allowed day, which is
/// before the end of that day in every time zone.
fn due_at(day: BusinessDate, report_days: u16) -> Result<i64, Fault> {
    let begin = Instant::parse(&format!("{day}T00:00:00.000Z"))
        .map_err(|_| Fault::Damaged("business day"))?;
    i64::from(report_days)
        .checked_mul(DAY_MILLIS)
        .and_then(|after| begin.unix_millis().checked_add(after))
        .ok_or(Fault::Damaged("business day"))
}

impl ReportModule {
    /// Works out who is reported for the day. If there is anybody, the obligation and its run
    /// come into being in the same transaction, once, however often the day is filled.
    pub(crate) async fn fill_cash(
        &self,
        context: &mut Context,
        set: &'static DataSet,
        day: BusinessDate,
        started: i64,
    ) -> Result<(), Fault> {
        let settings = self.settings();
        let Some(cash) = settings.cash.clone() else {
            return Err(GeneralError::FeatureDisabled.into());
        };
        let now = self.now();
        self.boundaries.step_boundary(Boundary::new(
            "report.FillCash",
            "store",
            Moment::BeforeChange,
        ));
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.FillCash"), |tx| {
                let cash = cash.clone();
                Box::pin(async move {
                    let lines = work_out(tx, &cash, day, started).await?;
                    filled(tx, set, &day.to_string(), now).await?;
                    if lines > 0 {
                        self.prepare_cash(tx, day, cash.report_days).await?;
                    }
                    Ok(())
                })
            })
            .await
    }

    async fn prepare_cash(
        &self,
        tx: &mut Tx<'_>,
        day: BusinessDate,
        report_days: u16,
    ) -> Result<(), Fault> {
        let due = due_at(day, report_days)?;
        let row = RowId::new(ReportId::new(self.clock(), self.random()).to_bytes());
        // Whoever prepares returns is reminded at once: the time is short.
        let params = (row, CASH, due, CASH, self.now().min(due));
        tx.run::<q::AddObligation>(params).await?;
        let settings = self.settings();
        let definition =
            Self::definition(&settings, CASH).ok_or(Fault::General(GeneralError::NotFound))?;
        let request = RequestReportRequest {
            definition_code: Code::parse(CASH).map_err(|_| invalid("definition_code"))?,
            period_from: day,
            period_to: day,
            format: (definition.formats.first().copied()).unwrap_or(ReportFormat::Csv),
            parameters: Vec::new(),
        };
        // It has personal columns and nobody who gives a reason: the law is the reason, and only
        // staff with the rights of such a report can see or send it.
        let spec = Self::spec(&settings, &definition, &request)?;
        self.queue(tx, &spec, &self.schedule_id()).await?;
        Ok(())
    }
}

async fn work_out(
    tx: &mut Tx<'_>,
    cash: &CashReport,
    day: BusinessDate,
    started: i64,
) -> Result<i64, Fault> {
    let mut currencies = Vec::new();
    let (mut persons, mut businesses) = (Vec::new(), Vec::new());
    for (person, business) in &cash.thresholds {
        if person.currency() != business.currency() {
            return Err(Fault::Damaged("threshold"));
        }
        currencies.push(person.currency().code().to_owned());
        persons.push(person.minor_units());
        businesses.push(business.minor_units());
    }
    let params = (
        &*day.to_string(),
        i32::from(cash.window_days),
        currencies.as_slice(),
        persons.as_slice(),
        businesses.as_slice(),
        started,
    );
    let row = tx.optional::<q::FillCash>(params).await?;
    Ok(row.ok_or(Fault::Damaged("cash"))?.0)
}
