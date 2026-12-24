// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Lists of accounts and lines, in pages.

use kit_contract::Token;
use kit_db::RowId;
use kit_ids::{Instant, JournalId, LedgerAccountId};
use kit_money::Currency;

use crate::accounts::{AccountRow, account};
use crate::page::{EARLIEST, LATEST, Page, read_place};
use crate::queries::{
    LinesByTimeDown, LinesByTimeUp, LinesOfAccountDown, LinesOfAccountUp, LinesOfMovementDown,
    LinesOfMovementUp, ListAccountsDown, ListAccountsOfOwnerDown, ListAccountsOfOwnerUp,
    ListAccountsUp, Now,
};
use crate::source::Source;
use crate::stored::{LineRow, line};
use crate::values::{Key, instant};
use crate::{
    Fault, Ledger, LedgerAccountClass, LedgerAccountStatus, ListAccountsRequest,
    ListAccountsResponse, ListLinesRequest, StoredLine,
};

/// A page of lines. `ListLinesResponse` of the interface cannot show a line that waits for the
/// roll-up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinePage {
    /// The lines of this page.
    pub lines: Vec<StoredLine>,
    /// The token of the next page; nothing at the end.
    pub next_page_token: Option<Token>,
    /// Every journal that was completed before this time is in the list.
    pub as_of: Instant,
}

/// Where a list goes on: the time and the ID of a row.
type Place = (i64, RowId);

fn start(newest_first: bool) -> Place {
    if newest_first {
        (LATEST, RowId::new([0xff; 16]))
    } else {
        (EARLIEST, RowId::new([0; 16]))
    }
}

async fn now(source: &mut Source<'_, '_>) -> Result<Instant, Fault> {
    let row = source.optional::<Now>(()).await?;
    instant(row.ok_or(Fault::Damaged("answer"))?.0)
}

impl Ledger {
    /// Accounts by code, class, owner, currency and status, by the time of their opening.
    ///
    /// # Errors
    /// `InvalidRequest` for a wrong size of a page or a token that did not come from here.
    pub async fn list_accounts<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
        request: &ListAccountsRequest,
    ) -> Result<ListAccountsResponse, Fault> {
        let page = Page::of(request.page_size, request.order_by)?;
        let after = read_place(
            request.page_token.as_ref(),
            |text| {
                let (time, id) = text.split_once('.')?;
                Some((time.parse().ok()?, LedgerAccountId::parse(id).ok()?))
            },
            |(time, id): &(i64, LedgerAccountId)| format!("{time}.{id}"),
        )?;
        let place = after.map_or_else(|| start(page.newest_first), |(time, id)| (time, id.row()));
        let mut source = source.into();
        let as_of = now(&mut source).await?;
        let rows = account_rows(&mut source, request, &page, place).await?;
        let accounts = rows.iter().map(account).collect::<Result<Vec<_>, _>>()?;
        let (accounts, next_page_token) = page.cut(accounts, |account| {
            format!("{}.{}", account.opened_at.unix_millis(), account.id)
        })?;
        Ok(ListAccountsResponse {
            accounts,
            next_page_token,
            as_of,
        })
    }

    /// Lines by account, movement, account code and business date, by the time of posting.
    /// Without an account or a movement the list goes through the journals of all accounts;
    /// then a business date keeps it short.
    ///
    /// # Errors
    /// `InvalidRequest` for a wrong size of a page or a token that did not come from here.
    pub async fn list_lines<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
        request: &ListLinesRequest,
    ) -> Result<LinePage, Fault> {
        let page = Page::of(request.page_size, request.order_by)?;
        let after = read_place(
            request.page_token.as_ref(),
            |text| {
                let (time, rest) = text.split_once('.')?;
                let (id, line_no) = rest.split_once('.')?;
                let id = JournalId::parse(id).ok()?;
                Some((time.parse().ok()?, id, line_no.parse().ok()?))
            },
            |(time, id, line_no): &(i64, JournalId, i32)| format!("{time}.{id}.{line_no}"),
        )?;
        let first = if page.newest_first { i32::MAX } else { 0 };
        let (place, line_no) = after.map_or_else(
            || (start(page.newest_first), first),
            |(time, id, line_no)| ((time, id.row()), line_no),
        );
        let mut source = source.into();
        let as_of = now(&mut source).await?;
        let rows = line_rows(&mut source, request, &page, place, line_no).await?;
        let (rows, next_page_token) = page.cut(rows, |(journal, line_no, .., time)| {
            let id = JournalId::read(*journal).map(|id| id.to_string());
            format!("{time}.{}.{line_no}", id.unwrap_or_default())
        })?;
        Ok(LinePage {
            lines: rows.iter().map(line).collect::<Result<_, _>>()?,
            next_page_token,
            as_of,
        })
    }
}

async fn account_rows(
    source: &mut Source<'_, '_>,
    request: &ListAccountsRequest,
    page: &Page,
    (time, id): Place,
) -> Result<Vec<AccountRow>, Fault> {
    let code = request.code.as_ref().map(kit_contract::Code::as_str);
    let class = request.class.map(LedgerAccountClass::code);
    let currency = request.currency.map(Currency::code);
    let status = request.status.map(LedgerAccountStatus::code);
    let limit = page.limit();
    let Some(owner) = request.owner_ref.as_ref().map(ToString::to_string) else {
        let params = (code, class, currency, status, time, id, limit);
        return Ok(if page.newest_first {
            source.all::<ListAccountsDown>(params).await?
        } else {
            source.all::<ListAccountsUp>(params).await?
        });
    };
    let params = (code, class, currency, status, time, id, limit, &*owner);
    Ok(if page.newest_first {
        source.all::<ListAccountsOfOwnerDown>(params).await?
    } else {
        source.all::<ListAccountsOfOwnerUp>(params).await?
    })
}

async fn line_rows(
    source: &mut Source<'_, '_>,
    request: &ListLinesRequest,
    page: &Page,
    (time, id): Place,
    line_no: i32,
) -> Result<Vec<LineRow>, Fault> {
    let account = request.account_id.map(Key::row);
    let movement = request.movement_id.map(Key::row);
    let code = request.code.as_ref().map(kit_contract::Code::as_str);
    let day = request.business_date.map(|day| day.to_string());
    let day = day.as_deref();
    let params = (
        account,
        movement,
        code,
        day,
        time,
        id,
        line_no,
        page.limit(),
    );
    let rows = match (account, movement, page.newest_first) {
        (Some(_), _, true) => source.all::<LinesOfAccountDown>(params).await?,
        (Some(_), _, false) => source.all::<LinesOfAccountUp>(params).await?,
        (None, Some(_), true) => source.all::<LinesOfMovementDown>(params).await?,
        (None, Some(_), false) => source.all::<LinesOfMovementUp>(params).await?,
        (None, None, true) => source.all::<LinesByTimeDown>(params).await?,
        (None, None, false) => source.all::<LinesByTimeUp>(params).await?,
    };
    Ok(rows)
}
