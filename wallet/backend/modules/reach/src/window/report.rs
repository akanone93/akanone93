// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Merchant categories of a window (`RCH-075`), refused sales (`RCH-074`) and the report of the
//! board (`RCH-078`). Nothing here names a person.

use kit_contract::{Code, Refusal};
use kit_db::{Cause, Context, DbError, Rx};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_money::{Currency, Money};

use super::books::approved;
use crate::fault::{Fault, refusal};
use crate::preferences::row_of;
use crate::queries::{CountRefusal, ListProfit, ReadMember, SumCharity, SumRefusals};
use crate::{
    CheckMerchantCategoryRequest, CheckMerchantCategoryResponse, GetBoardReportRequest,
    GetBoardReportResponse, ReachContractType, ReachError, ReachModule, ReachProfitLine,
};

/// Counts a refusal in a transaction of its own, so that it stays although the call is
/// refused. A count that cannot be written changes no refusal.
async fn count(
    boundaries: &Boundaries,
    ctx: &mut Context,
    window: &str,
    kind: &'static str,
    what: &str,
) {
    let cause = Cause::operation("reach.CountRefusal");
    let boundary = Boundary::new("reach.Count", "store", Moment::BeforeChange);
    boundaries.step_boundary(boundary);
    ctx.transaction_boxed(cause, |tx| {
        Box::pin(async move {
            tx.run::<CountRefusal>((window, kind, what)).await?;
            Ok::<_, DbError>(())
        })
    })
    .await
    .ok();
}

struct Counts {
    sales: i64,
    categories: i64,
    charity: Vec<(String, i64)>,
    profit: Vec<(String, String, String, String, i64, Option<i64>)>,
}

async fn read_counts(rx: &mut Rx<'_>, period: [&str; 3]) -> Result<Counts, DbError> {
    let [window, from, to] = period;
    let refusals = rx.optional::<SumRefusals>((window, from, to)).await?;
    let (sales, categories) = refusals.unwrap_or_default();
    Ok(Counts {
        sales,
        categories,
        charity: rx.all::<SumCharity>((window, from, to)).await?,
        profit: rx.all::<ListProfit>((window, from, to)).await?,
    })
}

fn money(currency: &str, minor: i64) -> Result<Money, Fault> {
    let currency = Currency::parse(currency).map_err(|_| Fault::Damaged("currency"))?;
    Ok(Money::new(currency, minor))
}

fn profit_line(
    row: (String, String, String, String, i64, Option<i64>),
) -> Result<ReachProfitLine, Fault> {
    let (product, from, to, currency, expected, actual) = row;
    let day = |text: &str| kit_ids::CalendarDate::parse(text).map_err(|_| Fault::Damaged("day"));
    Ok(ReachProfitLine {
        product_code: Code::parse(&product).map_err(|_| Fault::Damaged("code"))?,
        from: day(&from)?,
        to: day(&to)?,
        expected: money(&currency, expected)?,
        actual: actual.map(|a| money(&currency, a)).transpose()?,
    })
}

impl ReachModule {
    async fn category(
        &self,
        ctx: &mut Context,
        request: &CheckMerchantCategoryRequest,
    ) -> Result<CheckMerchantCategoryResponse, Fault> {
        let party = row_of(request.party_id);
        let member = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<ReadMember>((party,)).await }))
            .await?;
        let Some((window, _)) = member.filter(|(_, state)| state != "none") else {
            return Ok(CheckMerchantCategoryResponse {});
        };
        let settings = self.settings_of_window()?;
        let wanted = request.category_code.as_str();
        let products: Vec<_> = settings
            .products
            .iter()
            .filter(|p| p.window == window)
            .collect();
        let known = settings.categories.iter().any(|c| c == wanted);
        let blocked = products
            .iter()
            .any(|p| p.blocked_categories.iter().any(|c| c == wanted));
        // A category that is not known, and a window of which nothing is known, are refused.
        if products.is_empty() || !known || blocked {
            count(&self.boundaries, ctx, &window, "category", wanted).await;
            return Err(ReachError::CategoryNotPermitted.into());
        }
        Ok(CheckMerchantCategoryResponse {})
    }

    pub(crate) async fn merchant_category(
        &self,
        ctx: &mut Context,
        request: CheckMerchantCategoryRequest,
    ) -> Result<CheckMerchantCategoryResponse, Refusal<ReachError>> {
        self.category(ctx, &request).await.map_err(refusal)
    }

    /// Whether a new sale of a product may be made; a refusal is counted for the board.
    ///
    /// # Errors
    /// `ContractApprovalMissing` without a valid approval document.
    pub async fn check_new_sale(
        &self,
        ctx: &mut Context,
        product: &str,
        contract: ReachContractType,
    ) -> Result<(), Refusal<ReachError>> {
        let Err(fault) = self.sellable(product, contract) else {
            return Ok(());
        };
        if let Fault::Refused(ReachError::ContractApprovalMissing) = fault {
            let settings = self.settings_of_window().map_err(refusal)?;
            let found = settings.products.iter().find(|p| p.code == product);
            if let Some(found) = found {
                count(&self.boundaries, ctx, &found.window, "sale", &found.code).await;
            }
        }
        Err(refusal(fault))
    }

    async fn board(
        &self,
        ctx: &mut Context,
        request: &GetBoardReportRequest,
    ) -> Result<GetBoardReportResponse, Fault> {
        let settings = self.settings_of_window()?;
        if request.to < request.from {
            return Err(Fault::invalid("to"));
        }
        let window = request.window_code.clone();
        let sold = settings.products.iter();
        let sold = sold.filter(|p| p.window == window.as_str() && approved(p, settings.today));
        let products = u32::try_from(sold.count()).map_err(|_| Fault::Damaged("count"))?;
        let balances = self.portfolio.balances(window.as_str()).await;
        let (from, to) = (request.from.to_string(), request.to.to_string());
        let counts = ctx
            .read_boxed(|rx| {
                let period = [window.as_str(), &from, &to];
                let period = period.map(str::to_owned);
                Box::pin(async move { read_counts(rx, [&period[0], &period[1], &period[2]]).await })
            })
            .await?;
        let count = |n: i64| u32::try_from(n).map_err(|_| Fault::Damaged("count"));
        let charity = counts.charity.iter().map(|(c, minor)| money(c, *minor));
        let profit = counts.profit.into_iter().map(profit_line);
        Ok(GetBoardReportResponse {
            products,
            refused_sales: count(counts.sales)?,
            blocked_attempts: count(counts.categories)?,
            charity: charity.collect::<Result<_, _>>()?,
            profit: profit.collect::<Result<_, _>>()?,
            balances_known: balances.is_some(),
            balances: balances.unwrap_or_default(),
        })
    }

    pub(crate) async fn board_report(
        &self,
        ctx: &mut Context,
        request: GetBoardReportRequest,
    ) -> Result<GetBoardReportResponse, Refusal<ReachError>> {
        self.board(ctx, &request).await.map_err(refusal)
    }
}
