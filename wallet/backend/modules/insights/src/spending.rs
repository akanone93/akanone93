// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `insight.GetSpending`.

use jiff::civil::Date;
use kit_contract::{Admitted, Token};
use kit_db::Context;

use crate::bounds::{one_more, whole};
use crate::calendar::{add_months, date, month_end};
use crate::entries::{Row, day, token, view};
use crate::gate::require;
use crate::module::session_party;
use crate::queries::{EntryParts, HistoryStart, MonthEntries, MonthSums};
use crate::summary::views;
use crate::{
    Fault, GetSpendingRequest, GetSpendingResponse, InsightEntry, InsightError, InsightModule,
    InsightState, op,
};

/// The first month of which the history holds every day.
fn first_full(start: Date) -> Result<Date, Fault> {
    let first = start.first_of_month();
    if start == first {
        Ok(first)
    } else {
        add_months(first, 1)
    }
}

/// The place after which the next page begins: day and entry.
fn place(token: Option<&Token>) -> Result<Option<(String, String)>, Fault> {
    let Some(token) = token else {
        return Ok(None);
    };
    let wrong = || Fault::invalid("page_token");
    let (day, entry) = token.as_str().split_once('.').ok_or_else(wrong)?;
    date(day).map_err(|_| wrong())?;
    kit_contract::UuidText::parse(entry).map_err(|_| wrong())?;
    Ok(Some((day.to_owned(), entry.to_owned())))
}

struct Asked {
    party: String,
    month: String,
    end: String,
    since: String,
    category: Option<String>,
    receiver: Option<String>,
    after: Option<(String, String)>,
    size: u32,
    rows: u32,
}

impl InsightModule {
    fn asked(&self, party: String, request: &GetSpendingRequest) -> Result<(Asked, Date), Fault> {
        let current = self.today()?.first_of_month();
        let month = match request.month {
            Some(month) => date(&month.to_string())?.first_of_month(),
            None => current,
        };
        if month > current || month < add_months(current, -120)? {
            return Err(Fault::invalid("month"));
        }
        let size = request.page_size.unwrap_or(20);
        if !(1..=100).contains(&size) {
            return Err(Fault::invalid("page_size"));
        }
        let asked = Asked {
            party,
            month: month.to_string(),
            end: month_end(month)?.to_string(),
            since: add_months(month, -3)?.to_string(),
            category: request.category.as_ref().map(|c| c.as_str().to_owned()),
            receiver: request.receiver_key.as_ref().map(|t| t.as_str().to_owned()),
            after: place(request.page_token.as_ref())?,
            size,
            rows: self.settings.sum_rows,
        };
        Ok((asked, month))
    }

    pub(crate) async fn spending(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetSpending>,
        request: &GetSpendingRequest,
    ) -> Result<GetSpendingResponse, Fault> {
        let party = session_party(admitted)?;
        let person = party.to_string();
        self.freshen(ctx, party).await?;
        let standing = self.standing("insight.GetSpending", party).await;
        let found = self.analysis(ctx, &person).await?;
        require(&found, standing)?;
        if found.state != InsightState::Ready {
            return Err(InsightError::NotReady.into());
        }
        let (asked, month) = self.asked(person, request)?;
        let (sums, start, rows, divided) = read(ctx, &asked).await?;
        // Without history a comparison is possible three months from now.
        let from = match start {
            Some((start,)) => add_months(first_full(date(&start)?)?, 3)?,
            None => add_months(self.today()?.first_of_month(), 3)?,
        };
        let compare = month >= from;
        let size = usize::try_from(asked.size).map_err(|_| Fault::invalid("page_size"))?;
        let next = rows
            .get(size.saturating_sub(1))
            .filter(|_| rows.len() > size);
        let next = next
            .map(|row| token(&format!("{}.{}", row.6, row.0)))
            .transpose()?;
        let entries = rows
            .iter()
            .take(size)
            .map(|row| view(row, &divided))
            .collect::<Result<Vec<InsightEntry>, _>>()?;
        let as_of = found.synced_to.as_deref().map(crate::module::instant);
        Ok(GetSpendingResponse {
            as_of: as_of.transpose()?,
            month: day(&asked.month)?,
            currencies: views(&whole(sums, asked.rows)?, &asked.month, compare)?,
            comparable_from: (!compare).then(|| day(&from.to_string())).transpose()?,
            entries,
            next_page_token: next,
        })
    }
}

type Read = (
    Vec<crate::summary::SumRow>,
    Option<(String,)>,
    Vec<Row>,
    Vec<crate::entries::PartRow>,
);

async fn read(ctx: &mut Context, asked: &Asked) -> Result<Read, Fault> {
    ctx.read_boxed(|rx| {
        Box::pin(async move {
            let party = asked.party.clone();
            let sums = rx
                .all::<MonthSums>((&party, &asked.since, &asked.end, one_more(asked.rows)))
                .await?;
            let start = rx.optional::<HistoryStart>((&party,)).await?;
            let after = asked.after.clone();
            // One more than asked for, to know whether a next page exists.
            let limit = i64::from(asked.size).saturating_add(1);
            let params = (
                &*party,
                &*asked.month,
                &*asked.end,
                asked.category.as_deref(),
                asked.receiver.as_deref(),
                after.as_ref().map(|a| a.0.as_str()),
                after.as_ref().map(|a| a.1.as_str()),
                limit,
            );
            let rows = rx.all::<MonthEntries>(params).await?;
            let ids: Vec<String> = rows.iter().map(|row| row.0.clone()).collect();
            let divided = rx.all::<EntryParts>((&party, &ids)).await?;
            Ok::<_, Fault>((sums, start, rows, divided))
        })
    })
    .await
}
