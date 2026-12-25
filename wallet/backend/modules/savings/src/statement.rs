// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The calculation line by line (`SAV-023`): the stored inputs of each day and the postings.

use jiff::civil::Date;
use kit_contract::{Decimal, UuidText};
use kit_db::{Context, RowId};
use kit_ids::{BusinessDate, MovementId, PartyId, SavingsId};
use kit_money::{Currency, Money, Ppm};
use serde::Deserialize;

use crate::common::{id, read_row, rid};
use crate::deposit_row::fixed_accrual;
use crate::fault::{Fault, NOT_FOUND};
use crate::ports::Outside;
use crate::queries::{StatementDays, StatementPostings};
use crate::{
    GetInterestStatementRequest, GetInterestStatementResponse, SavingsInterestLine,
    SavingsInterestPosting, SavingsModule, decimal_text,
};

#[derive(Deserialize)]
struct Day {
    business_date: String,
    balance: i64,
    rate_ppm: i32,
    tier_code: String,
    terms_version: u32,
    accrued: String,
}

#[derive(Deserialize)]
struct Booked {
    id: String,
    from_date: String,
    to_date: String,
    gross: i64,
    tax: i64,
    net: i64,
    movement_id: Option<String>,
    correction: bool,
}

fn business(text: &str) -> Result<BusinessDate, Fault> {
    BusinessDate::parse(text).map_err(|_| Fault::Damaged)
}

fn line(day: &Day, currency: Currency) -> Result<SavingsInterestLine, Fault> {
    let accrued: i128 = day.accrued.parse().map_err(|_| Fault::Damaged)?;
    Ok(SavingsInterestLine {
        business_date: business(&day.business_date)?,
        balance: Money::new(currency, day.balance),
        rate: Ppm::new(day.rate_ppm).map_err(|_| Fault::Damaged)?,
        tier_code: crate::goals::code(&day.tier_code)?,
        terms_version: day.terms_version,
        accrued: Decimal::parse(&decimal_text(accrued)).map_err(|_| Fault::Damaged)?,
    })
}

fn booked(row: &Booked, currency: Currency) -> Result<SavingsInterestPosting, Fault> {
    let money = |units| Money::new(currency, units);
    let movement = row.movement_id.as_deref();
    Ok(SavingsInterestPosting {
        posting_id: UuidText::parse(&row.id).map_err(|_| Fault::Damaged)?,
        from_date: business(&row.from_date)?,
        to_date: business(&row.to_date)?,
        gross: money(row.gross),
        tax: money(row.tax),
        net: money(row.net),
        movement_id: movement.map(|m| id!(MovementId, m)).transpose()?,
        correction: row.correction,
    })
}

impl<O: Outside> SavingsModule<O> {
    pub(crate) async fn statement_flow(
        &self,
        ctx: &mut Context,
        reader: Option<PartyId>,
        request: GetInterestStatementRequest,
    ) -> Result<GetInterestStatementResponse, Fault> {
        let subject = SavingsId::parse(&request.subject_id.to_string()).map_err(|_| NOT_FOUND)?;
        let goal = match self.seen(ctx, subject).await {
            Ok(goal) => goal,
            Err(Fault::General(kit_errors::GeneralError::NotFound)) => {
                return self.deposit_statement(ctx, reader, subject, &request).await;
            }
            Err(other) => return Err(other),
        };
        if let Some(party) = reader
            && goal.owner()? != party
            && goal.controller()? != Some(party)
        {
            return Err(NOT_FOUND);
        }
        let currency = Currency::parse(&goal.currency).map_err(|_| Fault::Damaged)?;
        let bound = |given: Option<BusinessDate>, open: Date| {
            given.map_or_else(|| open.to_string(), |d| d.to_string())
        };
        let from = bound(request.from_date, Date::constant(1, 1, 1));
        let to = bound(request.to_date, Date::constant(9999, 12, 31));
        let (days, postings) = self.stored(ctx, rid!(subject), from, to).await?;
        let lines = days
            .iter()
            .map(|(text,)| line(&read_row(text)?, currency))
            .collect::<Result<_, _>>()?;
        let postings = postings
            .iter()
            .map(|(text,)| booked(&read_row(text)?, currency))
            .collect::<Result<_, _>>()?;
        Ok(GetInterestStatementResponse { lines, postings })
    }

    /// The days of a deposit, calculated from what was fixed at its opening.
    async fn deposit_statement(
        &self,
        ctx: &mut Context,
        reader: Option<PartyId>,
        deposit: SavingsId,
        request: &GetInterestStatementRequest,
    ) -> Result<GetInterestStatementResponse, Fault> {
        let d = self.deposit(ctx, rid!(deposit)).await?;
        if let Some(party) = reader
            && d.owner()? != party
        {
            return Err(NOT_FOUND);
        }
        let end = d.ended_on.as_deref().map(crate::common::date).transpose()?;
        let end = end.unwrap_or_else(|| self.outside.today().min(Date::constant(9999, 12, 30)));
        let start = crate::common::date(&d.opened_on)?;
        let currency = d.money(0)?.currency();
        let mut lines = Vec::new();
        for day in start
            .series(jiff::Span::new().days(1))
            .take_while(|x| *x < end)
            .take(1100)
        {
            let next = day.tomorrow().map_err(|_| Fault::Damaged)?;
            let (rate, count) = (d.rate_ppm, d.day_count()?);
            let decimals = currency.decimals();
            let accrued = fixed_accrual(d.remaining, rate, decimals, count, day, next);
            let text = day.to_string();
            let from = request.from_date.map(|x| x.to_string());
            let to = request.to_date.map(|x| x.to_string());
            if from.is_some_and(|f| text < f) || to.is_some_and(|t| text > t) {
                continue;
            }
            let stored = Day {
                business_date: text,
                balance: d.remaining,
                rate_ppm: rate,
                tier_code: d.product_code.clone(),
                terms_version: d.terms_version,
                accrued: accrued.ok_or(Fault::Damaged)?.to_string(),
            };
            lines.push(line(&stored, currency)?);
        }
        Ok(GetInterestStatementResponse {
            lines,
            postings: Vec::new(),
        })
    }

    async fn stored(
        &self,
        ctx: &mut Context,
        subject: RowId,
        from: String,
        to: String,
    ) -> Result<(Vec<(String,)>, Vec<(String,)>), Fault> {
        ctx.read_boxed(|rx| {
            let (from, to) = (&from, &to);
            Box::pin(async move {
                let span = (subject, from.as_str(), to.as_str());
                let days = rx.all::<StatementDays>(span).await?;
                let postings = rx.all::<StatementPostings>(span).await?;
                Ok::<_, Fault>((days, postings))
            })
        })
        .await
    }
}
