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
        let goal = self.seen(ctx, subject).await?;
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
