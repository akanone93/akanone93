// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The limits across loans (LND-006, LND-007).

use kit_contract::{Code, Refusal};
use kit_db::Tx;
use kit_ids::{ApplicationId, PartyId};
use kit_money::Money;

use crate::fault::{Fault, refusal};
use crate::product::{Product, Terms};
use crate::queries::{OwnLoad, Release, Reserve, Used};
use crate::{LendingError, LendingModule};

/// A reservation that is asked for. Amounts are in the currency of the product.
#[derive(Clone, Copy, Debug)]
pub struct Reservation<'a> {
    /// The application.
    pub application: ApplicationId,
    /// Who would owe.
    pub borrower: PartyId,
    /// The product version.
    pub product: &'a Product,
    /// The amount.
    pub wanted: i64,
    /// Below this nothing is reserved: the product minimum for an offer, the amount itself for
    /// an acceptance.
    pub minimum: i64,
}

/// What both limits leave free of what `used` takes: in all, and in the group.
pub(crate) fn rest(
    terms: &Terms,
    product: &Product,
    used: Option<(i64, i64)>,
) -> Result<i64, Fault> {
    let (total, group) = used.ok_or(Fault::Damaged)?;
    let group_rest = product.exposure_max.saturating_sub(group);
    let total_rest = terms.exposure_limit(product.currency).saturating_sub(total);
    Ok(group_rest.min(total_rest).max(0))
}

/// What is free, read in the transaction of a change.
pub(crate) async fn free(
    tx: &mut Tx<'_>,
    terms: &Terms,
    product: &Product,
    borrower: PartyId,
) -> Result<i64, Fault> {
    let borrower = borrower.to_string();
    let params = (
        &*borrower,
        product.currency.code(),
        &*product.exposure_group,
    );
    let used = tx.optional::<Used>(params).await?;
    rest(terms, product, used)
}

/// Refuses where the product minimum does not fit any more.
pub(crate) fn enough(product: &Product, free: i64) -> Result<(), LendingError> {
    if free >= product.amount_min {
        return Ok(());
    }
    Err(LendingError::ExposureLimit {
        possible: Money::new(product.currency, free),
    })
}

/// Frees what an application has reserved.
pub(crate) async fn release(tx: &mut Tx<'_>, application: &str) -> Result<(), Fault> {
    tx.optional::<Release>((application,)).await?;
    Ok(())
}

/// Reserves within both limits in a transaction.
pub(crate) async fn hold(
    tx: &mut Tx<'_>,
    terms: &Terms,
    ask: Reservation<'_>,
) -> Result<Money, Fault> {
    let product = ask.product;
    let reference = ask.application.to_string();
    let borrower = ask.borrower.to_string();
    let group = Code::parse(&product.exposure_group);
    group.map_err(|_| Fault::Damaged)?;
    let params = (
        &*reference,
        &*borrower,
        &*product.exposure_group,
        product.currency.code(),
        ask.wanted,
        ask.minimum,
        product.exposure_max,
        terms.exposure_limit(product.currency),
    );
    let answer = tx.optional::<Reserve>(params).await?;
    let (granted, possible) = answer.ok_or(Fault::Damaged)?;
    match granted {
        Some(granted) => Ok(Money::new(product.currency, granted)),
        None => Err(Fault::Own(LendingError::ExposureLimit {
            possible: Money::new(product.currency, possible),
        })),
    }
}

impl LendingModule {
    /// Reserves exposure under a lock of the borrower and answers with the amount, which can be
    /// below the wanted one. The transaction of the offer or acceptance holds it.
    ///
    /// # Errors
    /// [`LendingError::ExposureLimit`] where the minimum does not fit.
    pub async fn reserve(
        &self,
        tx: &mut Tx<'_>,
        terms: &Terms,
        ask: Reservation<'_>,
    ) -> Result<Money, Refusal<LendingError>> {
        hold(tx, terms, ask).await.map_err(refusal)
    }
}

impl LendingModule {
    /// What the borrower already pays each month to this module, and what the limits count.
    pub(crate) async fn owed(
        &self,
        ctx: &mut kit_db::Context,
        row: &crate::row::Row,
        product: &Product,
    ) -> Result<(i64, Option<(i64, i64)>), Fault> {
        let borrower = row.borrower.clone();
        let (currency, group) = (product.currency.code(), product.exposure_group.clone());
        let used = ctx
            .read_boxed(|rx| {
                let (borrower, group) = (borrower.clone(), group.clone());
                Box::pin(async move {
                    let params = (&*borrower, currency, &*group);
                    Ok::<_, Fault>(rx.optional::<Used>(params).await?)
                })
            })
            .await?;
        let own = ctx
            .read_boxed(|rx| {
                let borrower = borrower.clone();
                Box::pin(async move {
                    let found = rx.optional::<OwnLoad>((&borrower, currency)).await?;
                    Ok::<_, Fault>(found.map_or(0, |(load,)| load))
                })
            })
            .await?;
        Ok((own, used))
    }
}
