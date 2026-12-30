// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.CheckCover` (LND-100): what it would cost to borrow what a payment lacks. It only
//! reads; borrowing is an application, an offer and an acceptance of its own.

use kit_contract::{Code, Principal};
use kit_db::Context;
use kit_money::Money;

use crate::access::{Borrower, Wish};
use crate::cost;
use crate::exposure;
use crate::fault::Fault;
use crate::queries::Used;
use crate::schedule::schedule;
use crate::{
    CheckCoverRequest, CheckCoverResponse, LendingModule, LendingProductKind, LendingTermUnit,
};

const NONE: CheckCoverResponse = CheckCoverResponse {
    offered: false,
    product_code: None,
    fee: None,
    total: None,
    yearly_cost: None,
};

impl LendingModule {
    /// Offered only where the whole lacking amount can be lent to this person.
    pub(crate) async fn cover(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &CheckCoverRequest,
    ) -> Result<CheckCoverResponse, Fault> {
        let who = Borrower::of(principal)?;
        self.check_right(who, Wish::Read).await?;
        let (lacking, currency) = (request.lacking.minor_units(), request.lacking.currency());
        if lacking <= 0 {
            return Err(Fault::invalid("lacking"));
        }
        let terms = self.terms().await?;
        let way = self.way(principal).await?;
        let found = terms.offered().into_iter().find(|p| {
            p.kind == LendingProductKind::Cover
                && p.term_unit == LendingTermUnit::Days
                && p.currency == currency
                && (p.amount_min..=p.amount_max).contains(&lacking)
                && way.offers(&terms, p)
        });
        let Some(product) = found.cloned().filter(|_| !terms.connected) else {
            return Ok(NONE);
        };
        if self.obstacle(who, &product, &terms).await?.is_some() {
            return Ok(NONE);
        }
        let borrower = who.id().to_string();
        let used = ctx
            .read_boxed(|rx| {
                let (borrower, product) = (borrower.clone(), product.clone());
                Box::pin(async move {
                    let currency = product.currency.code();
                    let params = (&*borrower, currency, &*product.exposure_group);
                    Ok::<_, Fault>(rx.optional::<Used>(params).await?)
                })
            })
            .await?;
        if exposure::rest(&terms, &product, used)? < lacking {
            return Ok(NONE);
        }
        let today = self.today()?;
        let days = jiff::Span::new().days(i64::from(product.term_min));
        let due = today.checked_add(days).map_err(|_| Fault::Damaged)?;
        let plan = product.plan(lacking, product.term_min, today, due);
        let Some(plan) = plan.filter(|plan| plan.instalments == 1) else {
            return Ok(NONE);
        };
        let calendar = &self.outside.calendar;
        let made = schedule(&plan, |day| calendar.business(day));
        let made = made.map_err(|_| Fault::Damaged)?;
        // A cost that cannot be shown is not offered.
        let Ok(yearly) = cost::of_schedule(&made, today, plan.rhythm, terms.cost_method) else {
            return Ok(NONE);
        };
        Ok(CheckCoverResponse {
            offered: true,
            product_code: Some(Code::parse(&product.code).map_err(|_| Fault::Damaged)?),
            fee: Some(Money::new(currency, made.total_cost)),
            total: Some(Money::new(currency, made.total_repaid)),
            yearly_cost: Some(yearly),
        })
    }
}
