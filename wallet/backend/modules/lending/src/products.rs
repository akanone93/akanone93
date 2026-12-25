// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `lending.ListProducts` and `lending.CheckEligibility`.

use kit_contract::{Code, Principal};
use kit_db::Context;
use kit_ids::Instant;
use kit_money::Money;

use crate::access::{Borrower, Wish};
use crate::cost::CostMethod;
use crate::fault::Fault;
use crate::product::{Product, Terms};
use crate::queries::Used;
use crate::{
    CheckEligibilityRequest, CheckEligibilityResponse, LendingCostMethod, LendingDataUse,
    LendingError, LendingModule, LendingProduct, ListProductsResponse, exposure,
};

/// The data that an application uses, from where and why (LND-010).
const USES: [(&str, &str, &str); 3] = [
    ("profile", "parties", "credit_application"),
    ("bureau_report", "credit_bureau", "bureau_request"),
    ("account_history", "accounts", "credit_assessment"),
];

fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged)
}

pub(crate) fn data_uses() -> Result<Vec<LendingDataUse>, Fault> {
    let one = |(data, source, purpose): &(&str, &str, &str)| {
        Ok(LendingDataUse {
            data_code: code(data)?,
            source_code: code(source)?,
            purpose_code: code(purpose)?,
        })
    };
    USES.iter().map(one).collect()
}

fn shown(terms: &Terms, product: &Product) -> Result<LendingProduct, Fault> {
    let (yearly_cost, ..) = product.highest_cost(terms).map_err(|_| Fault::Damaged)?;
    Ok(LendingProduct {
        code: code(&product.code)?,
        version: product.version,
        kind: product.kind,
        amount_min: Money::new(product.currency, product.amount_min),
        amount_max: Money::new(product.currency, product.amount_max),
        term_min: product.term_min,
        term_max: product.term_max,
        term_unit: product.term_unit,
        rhythm: product.rhythm,
        interest_method: product.interest,
        yearly_rate: product.yearly_rate,
        yearly_cost,
        cost_method: match terms.cost_method {
            CostMethod::Effective => LendingCostMethod::Effective,
            CostMethod::Nominal => LendingCostMethod::Nominal,
        },
        cancellation_days: product.cancellation_days,
    })
}

impl LendingModule {
    pub(crate) async fn products_for(
        &self,
        principal: &Principal,
        now: Instant,
    ) -> Result<ListProductsResponse, Fault> {
        let who = Borrower::of(principal)?;
        self.check_right(who, Wish::Read).await?;
        let terms = self.terms().await?;
        let way = self.way(principal).await?;
        let mut products = Vec::new();
        for product in terms.offered() {
            // A product whose cost cannot be shown is not offered.
            if way.offers(&terms, product)
                && product.highest_cost(&terms).is_ok()
                && self.obstacle(who, product, &terms).await?.is_none()
            {
                products.push(shown(&terms, product)?);
            }
        }
        Ok(ListProductsResponse {
            products,
            as_of: now,
        })
    }

    pub(crate) async fn eligibility(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &CheckEligibilityRequest,
    ) -> Result<CheckEligibilityResponse, Fault> {
        let who = Borrower::of(principal)?;
        self.check_right(who, Wish::Read).await?;
        let terms = self.terms().await?;
        let product = terms.current(request.product_code.as_str());
        let product = product.ok_or(LendingError::ProductNotAvailable)?.clone();
        let way = self.way(principal).await?;
        allow(&terms, &product, &way)?;
        in_range(&product, request.amount, request.term)?;
        let mut reasons = Vec::new();
        if let Some((condition, _)) = self.obstacle(who, &product, &terms).await? {
            reasons.push(code(condition)?);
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
        let free = exposure::rest(&terms, &product, used)?;
        if exposure::enough(&product, free).is_err() {
            reasons.push(code("exposure_limit")?);
        }
        let eligible = reasons.is_empty();
        let most = product.amount_max.min(free);
        Ok(CheckEligibilityResponse {
            eligible,
            amount_max: eligible.then(|| Money::new(product.currency, most)),
            reason_codes: reasons,
            data_uses: data_uses()?,
        })
    }
}

/// Refuses a product on a channel or in a store that must not offer it (LND-004).
pub(crate) fn allow(
    terms: &Terms,
    product: &Product,
    way: &crate::access::Way,
) -> Result<(), Fault> {
    if way.offers(terms, product) {
        return Ok(());
    }
    let channels = product.other_channels(way.channel);
    let channels = channels.iter().map(|c| code(c)).collect::<Result<_, _>>()?;
    Err(LendingError::ChannelNotAllowed { channels }.into())
}

/// Refuses an amount or a term outside the product.
pub(crate) fn in_range(
    product: &Product,
    amount: Option<Money>,
    term: Option<u32>,
) -> Result<(), LendingError> {
    let amount_fits = amount.is_none_or(|amount| {
        amount.currency() == product.currency
            && (product.amount_min..=product.amount_max).contains(&amount.minor_units())
    });
    let term_fits = term.is_none_or(|term| {
        (product.term_min..=product.term_max).contains(&term) && product.instalments(term).is_some()
    });
    if amount_fits && term_fits {
        return Ok(());
    }
    Err(LendingError::AmountOrTermOutOfRange {
        amount_min: Money::new(product.currency, product.amount_min),
        amount_max: Money::new(product.currency, product.amount_max),
        term_min: product.term_min,
        term_max: product.term_max,
    })
}
