// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is fixed in the database for the contracts of the window: the price of a sale with
//! mark-up, late amounts for charity and the profit of sharing products (`RCH-072`, `073`).
//! The programs that sell and account call these inside their own transaction.

use kit_contract::{Refusal, Store};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::CalendarDate;
use kit_money::Money;

use super::rules::{LATE_ACCOUNT, check_products};
use crate::fault::{Fault, refusal};
use crate::queries::{AddLate, AddProfit, AddSale, ReadLate, ReadProfit, ReadSale, SetProfit};
use crate::settings::{Offering, WindowProduct, WindowSettings};
use crate::{ReachContractType, ReachError, ReachModule};

/// A period of profit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Period {
    /// First day.
    pub from: CalendarDate,
    /// Last day.
    pub to: CalendarDate,
}

/// The profit of a sharing product as it is shown: expected, which is **not guaranteed**, and,
/// once known, actual.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profit {
    /// The period.
    pub period: Period,
    /// Expected, not guaranteed.
    pub expected: Money,
    /// Actual; nothing while it is not known.
    pub actual: Option<Money>,
}

/// Whether the board has approved this product and the approval holds today.
pub(crate) fn approved(product: &WindowProduct, today: CalendarDate) -> bool {
    product
        .approval
        .as_ref()
        .is_some_and(|a| !a.reference.is_empty() && a.date <= today && today <= a.expiry)
}

fn positive(money: Money) -> Result<i64, Fault> {
    let minor = money.minor_units();
    (minor > 0).then_some(minor).ok_or(Fault::invalid("amount"))
}

impl ReachModule {
    pub(crate) fn settings_of_window(&self) -> Result<WindowSettings, Fault> {
        let settings = self.configuration.window();
        let settings = settings.ok_or(GeneralError::StoppedForSafety)?;
        check_products(&settings.products)?;
        Ok(settings)
    }

    /// A product of the window that may be sold today, with this contract.
    pub(crate) fn sellable(
        &self,
        code: &str,
        contract: ReachContractType,
    ) -> Result<WindowProduct, Fault> {
        let settings = self.settings_of_window()?;
        if settings.offering == Offering::Off {
            return Err(GeneralError::FeatureDisabled.into());
        }
        let product = settings.products.into_iter().find(|p| p.code == code);
        let product = product.filter(|p| p.contract == contract);
        let product = product.ok_or(GeneralError::NotFound)?;
        if !approved(&product, settings.today) {
            return Err(ReachError::ContractApprovalMissing.into());
        }
        Ok(product)
    }

    async fn sign(
        &self,
        tx: &mut Tx<'_>,
        sale: RowId,
        code: &str,
        price: Money,
    ) -> Result<(), Fault> {
        let minor = positive(price)?;
        let currency = price.currency().code().to_owned();
        let wanted = (code.to_owned(), currency.clone(), minor);
        if let Some(signed) = tx.optional::<ReadSale>((sale,)).await? {
            return (signed == wanted)
                .then_some(())
                .ok_or(GeneralError::KeyReused.into());
        }
        let product = self.sellable(code, ReachContractType::SaleWithMarkup)?;
        let params = (sale, code, &*product.window, &*currency, minor);
        if tx.run::<AddSale>(params).await? == 1 {
            return Ok(());
        }
        let signed = tx.optional::<ReadSale>((sale,)).await?;
        (signed == Some(wanted))
            .then_some(())
            .ok_or(GeneralError::KeyReused.into())
    }

    /// Fixes the price of a sale with mark-up at signing. A repeat with the same content does
    /// nothing.
    ///
    /// # Errors
    /// `ContractApprovalMissing` without a valid approval; `KeyReused` for a sale that is
    /// signed with another product or price.
    pub async fn sign_sale(
        &self,
        tx: &mut <kit_contract::DbStore as Store>::Transaction<'_>,
        sale: RowId,
        product: &str,
        price: Money,
    ) -> Result<(), Refusal<ReachError>> {
        self.sign(tx, sale, product, price).await.map_err(refusal)
    }

    /// Refuses to demand more for a sale than the price that was fixed.
    ///
    /// # Errors
    /// `InvalidRequest` for more than the price or another currency, `NotFound` for a sale that
    /// was never signed.
    pub async fn may_demand(
        &self,
        tx: &mut Tx<'_>,
        sale: RowId,
        total: Money,
    ) -> Result<(), Refusal<ReachError>> {
        let signed = tx.optional::<ReadSale>((sale,)).await;
        let found = signed.map_err(|e| refusal(e.into()))?;
        let (_, currency, price) = found.ok_or(GeneralError::NotFound)?;
        if currency != total.currency().code() || total.minor_units() > price {
            return Err(refusal(Fault::invalid("amount")));
        }
        Ok(())
    }

    async fn late(
        &self,
        tx: &mut Tx<'_>,
        charge: RowId,
        sale: RowId,
        amount: Money,
    ) -> Result<&'static str, Fault> {
        let minor = positive(amount)?;
        let currency = amount.currency().code().to_owned();
        let signed = tx.optional::<ReadSale>((sale,)).await?;
        let (_, sold_in, _) = signed.ok_or(GeneralError::NotFound)?;
        if sold_in != currency {
            return Err(Fault::invalid("amount"));
        }
        let added = tx.run::<AddLate>((charge, sale, &*currency, minor)).await?;
        if added == 0 {
            let booked = tx.optional::<ReadLate>((charge,)).await?;
            if booked != Some((sale, currency, minor)) {
                return Err(GeneralError::KeyReused.into());
            }
        }
        Ok(LATE_ACCOUNT)
    }

    /// Notes a late amount of a sale and gives the account to book it to: the one for charity,
    /// never income. The price of the sale stays as it is. A repeat books nothing more.
    ///
    /// # Errors
    /// `NotFound` without the sale, `InvalidRequest` for no amount or another currency,
    /// `KeyReused` for the same charge with other content.
    pub async fn book_late(
        &self,
        tx: &mut Tx<'_>,
        charge: RowId,
        sale: RowId,
        amount: Money,
    ) -> Result<&'static str, Refusal<ReachError>> {
        self.late(tx, charge, sale, amount).await.map_err(refusal)
    }

    async fn profit_of(
        &self,
        tx: &mut Tx<'_>,
        code: &str,
        period: Period,
        expected: Money,
        actual: Option<Money>,
    ) -> Result<Profit, Fault> {
        let settings = self.settings_of_window()?;
        let product = settings
            .products
            .iter()
            .find(|p| p.code == code && p.contract == ReachContractType::ProfitSharing);
        let product = product.ok_or(GeneralError::NotFound)?;
        let (from, to) = (period.from.to_string(), period.to.to_string());
        let currency = expected.currency();
        if period.to < period.from || expected.minor_units() < 0 {
            return Err(Fault::invalid("period"));
        }
        let params = (
            &*product.window,
            code,
            &*from,
            &*to,
            currency.code(),
            expected.minor_units(),
        );
        tx.run::<AddProfit>(params).await?;
        if let Some(actual) = actual {
            if actual.currency() != currency {
                return Err(Fault::invalid("amount"));
            }
            let params = (code, &*from, &*to, currency.code(), actual.minor_units());
            tx.run::<SetProfit>(params).await?;
        }
        let stored = tx
            .optional::<ReadProfit>((code, &from, &to, currency.code()))
            .await?;
        let (stored_expected, stored_actual) = stored.ok_or(Fault::Damaged("profit"))?;
        let money = |minor| Money::new(currency, minor);
        let same = stored_expected == expected.minor_units()
            && actual.is_none_or(|a| stored_actual == Some(a.minor_units()));
        if !same {
            return Err(GeneralError::KeyReused.into());
        }
        Ok(Profit {
            period,
            expected: money(stored_expected),
            actual: stored_actual.map(money),
        })
    }

    /// Writes the expected profit of a period and, once known, the actual one, and gives what
    /// is shown. Neither is written over.
    ///
    /// # Errors
    /// `NotFound` for a product that shares no profit, `KeyReused` for another figure than the
    /// one that stands.
    pub async fn record_profit(
        &self,
        tx: &mut Tx<'_>,
        product: &str,
        period: Period,
        expected: Money,
        actual: Option<Money>,
    ) -> Result<Profit, Refusal<ReachError>> {
        let shown = self.profit_of(tx, product, period, expected, actual).await;
        shown.map_err(refusal)
    }
}
