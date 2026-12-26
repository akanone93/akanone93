// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.GetLoan` and `lending.ListLoans`. A customer sees the own loans only. With a
//! lender that keeps the loan and no copy of it, nothing is shown (LND-151).

use kit_contract::{Caller, Principal, Token};
use kit_db::Context;
use kit_ids::{CalendarDate, Instant};

use crate::access::{Borrower, Wish};
use crate::fault::Fault;
use crate::loan::Loan;
use crate::offer::Line;
use crate::queries::LoansOf;
use crate::{
    GetLoanRequest, GetLoanResponse, LendingError, LendingInstalment, LendingModule,
    ListLoansRequest, ListLoansResponse,
};

const PAGE: u32 = 20;
const MOST: u32 = 100;

fn instalment(loan: &Loan, line: &Line) -> Result<LendingInstalment, Fault> {
    let day = |text: &str| CalendarDate::parse(text).map_err(|_| Fault::Damaged);
    Ok(LendingInstalment {
        number: line.n,
        due_date: day(&line.due)?,
        pay_date: day(&line.pay)?,
        principal: loan.money(line.principal)?,
        interest: loan.money(line.interest)?,
        fees: loan.money(line.fees)?,
        outstanding: loan.money(line.outstanding)?,
    })
}

impl LendingModule {
    /// The party whose loans the caller may see; none for staff.
    async fn seen(&self, principal: &Principal) -> Result<Option<String>, Fault> {
        if principal.caller() == Caller::Staff {
            return Ok(None);
        }
        let who = Borrower::of(principal)?;
        self.check_right(who, Wish::Read).await?;
        Ok(Some(who.id().to_string()))
    }

    pub(crate) async fn one_loan(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &GetLoanRequest,
        now: Instant,
    ) -> Result<GetLoanResponse, Fault> {
        let seen = self.seen(principal).await?;
        if self.terms().await?.connected {
            return Err(LendingError::ProviderUnavailable.into());
        }
        let loan = self.loan(ctx, request.loan_id).await?;
        if seen.is_some_and(|party| party != loan.borrower) {
            return Err(Fault::not_found());
        }
        let lines = loan.schedule.iter();
        Ok(GetLoanResponse {
            instalments: lines
                .map(|line| instalment(&loan, line))
                .collect::<Result<_, _>>()?,
            loan: loan.shown()?,
            as_of: now,
        })
    }

    pub(crate) async fn loans(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &ListLoansRequest,
        now: Instant,
    ) -> Result<ListLoansResponse, Fault> {
        let asked = request.party_id.map(|p| p.to_string());
        let party = match (self.seen(principal).await?, asked) {
            (Some(own), Some(asked)) if own != asked => return Err(Fault::not_found()),
            (Some(own), _) => own,
            (None, asked) => asked.ok_or(Fault::invalid("partyId"))?,
        };
        if self.terms().await?.connected {
            return Err(LendingError::ProviderUnavailable.into());
        }
        let size = request.page_size.unwrap_or(PAGE).clamp(1, MOST);
        let after = request.page_token.as_ref().map_or("", Token::as_str);
        let after = after.to_owned();
        let limit = i64::from(size).saturating_add(1);
        let mut found = ctx
            .read_boxed(|rx| {
                let (party, after) = (party.clone(), after.clone());
                Box::pin(async move {
                    Ok::<_, Fault>(rx.all::<LoansOf>((&party, &after, limit)).await?)
                })
            })
            .await?;
        let size = usize::try_from(size).map_err(|_| Fault::Damaged)?;
        let more = found.len() > size;
        found.truncate(size);
        let mut entries = Vec::new();
        for (id,) in &found {
            let id = kit_ids::LoanId::parse(id).map_err(|_| Fault::Damaged)?;
            entries.push(self.loan(ctx, id).await?.shown()?);
        }
        let next = found.last().filter(|_| more);
        let next = next.map(|(id,)| Token::parse(id));
        Ok(ListLoansResponse {
            next_page_token: next.transpose().map_err(|_| Fault::Damaged)?,
            entries,
            as_of: now,
        })
    }
}
