// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The import of billers and products as a new version of the catalogue (PMT-001, PMT-002).
//! A list that is missing, empty, faulty or would stop too many billers changes nothing.

use std::collections::BTreeSet;

use kit_contract::Wire;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::BillerId;
use serde_json::{Value, json};

use super::check::{check_biller, texts};
use crate::biller::source_word;
use crate::fault::Fault;
use crate::module::PaymentModule;
use crate::ports::{ImportedBiller, ImportedProduct, Outside, Rules};
use crate::queries::{
    LockCatalogue, NewVersion, Refreshed, Removal, RestoreReturned, StopMissing, UpsertBillers,
    UpsertProducts, WithdrawMissing,
};
use crate::{PaymentBillerSource, PaymentError, PaymentText};

type Listed = Vec<(PaymentBillerSource, ImportedBiller)>;

/// The rows of one import as the database reads them.
struct Rows {
    billers: String,
    codes: String,
    products: String,
    count: i32,
}

fn biller_row(source: PaymentBillerSource, biller: &ImportedBiller, id: &BillerId) -> Value {
    let mut shown = biller.shown.clone();
    shown.biller_id = *id;
    shown.source = source;
    let rule = &shown.amount_rule;
    json!({
        "id": id.to_string(), "source": source_word(source),
        "external_code": biller.external_code, "details": shown.write().to_string(),
        "ussd_code": shown.ussd_code.as_ref().map(kit_contract::Code::as_str),
        "category": shown.category.as_str(), "region": shown.region.as_str(),
        "kind": shown.kind.code(), "currency": biller.currency.code(),
        "minimum": rule.minimum.map(kit_money::Money::minor_units),
        "maximum": rule.maximum.map(kit_money::Money::minor_units),
        "partial_allowed": rule.partial_allowed, "overpay_allowed": rule.overpay_allowed,
        "reads_bill": shown.reads_bill, "returns_token": shown.returns_token,
        "returns_receipt": shown.returns_official_receipt,
        "fee_rule_ref": biller.fee_rule_ref,
    })
}

fn product_row(product: &ImportedProduct, listed: &Listed) -> Result<Value, &'static str> {
    let owner = listed
        .iter()
        .find(|(s, b)| {
            *s == PaymentBillerSource::Connector && b.external_code == product.biller_code
        })
        .ok_or("product_biller")?;
    let names: Vec<Value> = product
        .names
        .iter()
        .map(|(language, text)| json!({"language": language, "text": text}))
        .collect();
    let read: Result<Vec<PaymentText>, _> = names.iter().cloned().map(Wire::accept).collect();
    texts(&read.map_err(|_| "product_name")?, &[])?;
    let price = product.price;
    if price.minor_units() <= 0 || price.currency() != owner.1.currency {
        return Err("product_price");
    }
    let validity = product.validity.as_deref();
    let fits = validity.is_none_or(|v| kit_contract::Duration::parse(v).is_ok());
    if !fits || kit_contract::Code::parse(&product.product_id).is_err() {
        return Err("product");
    }
    let details = json!({"names": names, "validity": validity}).to_string();
    Ok(json!({
        "id": product.product_id, "source": "connector", "external_code": product.biller_code,
        "details": details, "price": price.minor_units(), "currency": price.currency().code(),
    }))
}

/// Checks the whole list and writes it as rows; one fault fails the import.
fn rows(
    listed: &Listed,
    products: &[ImportedProduct],
    rules: &Rules,
    mut id: impl FnMut() -> BillerId,
) -> Result<Rows, &'static str> {
    let (mut codes, mut ussd) = (BTreeSet::new(), BTreeSet::new());
    let (mut billers, mut named) = (Vec::new(), Vec::new());
    for (source, biller) in listed {
        check_biller(biller, *source, &rules.languages)?;
        let word = source_word(*source);
        if !codes.insert((word, biller.external_code.as_str())) {
            return Err("duplicate_biller");
        }
        let code = biller.shown.ussd_code.as_ref();
        if code.is_some_and(|c| !ussd.insert(c.as_str().to_owned())) {
            return Err("duplicate_ussd_code");
        }
        billers.push(biller_row(*source, biller, &id()));
        named.push(json!({"source": word, "external_code": biller.external_code}));
    }
    let mut seen = BTreeSet::new();
    let products: Result<Vec<Value>, &str> = products
        .iter()
        .map(|p| {
            let new = seen.insert(p.product_id.as_str());
            new.then_some(()).ok_or("duplicate_product")?;
            product_row(p, listed)
        })
        .collect();
    Ok(Rows {
        count: i32::try_from(billers.len()).map_err(|_| "size")?,
        billers: Value::Array(billers).to_string(),
        codes: Value::Array(named).to_string(),
        products: Value::Array(products?).to_string(),
    })
}

/// Whether stopping these would pass the bound of `payment.catalogueMaxRemoval`.
fn too_many(live: i64, removed: i64, bound: u32) -> bool {
    removed.saturating_mul(100) > live.saturating_mul(i64::from(bound))
}

impl<O: Outside> PaymentModule<O> {
    /// The billers of both sources, or the code of the alert.
    async fn listed(&self) -> Result<(Listed, Vec<ImportedProduct>), &'static str> {
        let failed = |_| "catalogue_import_failed";
        let connector = self.outside.list_billers().await.map_err(failed)?;
        let own = self.outside.own_billers().await.map_err(failed)?;
        let products = self.outside.list_products().await.map_err(failed)?;
        let connector = connector
            .into_iter()
            .map(|b| (PaymentBillerSource::Connector, b));
        let own = own
            .into_iter()
            .map(|b| (PaymentBillerSource::Institution, b));
        let listed: Listed = connector.chain(own).collect();
        if listed.is_empty() || listed.len() > 1_000 {
            return Err("catalogue_import_empty_or_too_large");
        }
        Ok((listed, products))
    }

    async fn store(&self, ctx: &mut Context, rows: &Rows, rules: &Rules) -> Result<bool, Fault> {
        let bound = rules.catalogue_max_removal;
        self.boundaries.step_boundary(Boundary::new(
            "payment.ImportCatalogue",
            "store",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("payment.ImportCatalogue"), |tx| {
            Box::pin(async move {
                tx.all::<LockCatalogue>(()).await?;
                let counted = tx.all::<Removal>((&rows.codes,)).await?;
                let (live, removed, connector) = *counted.first().ok_or(Fault::Damaged("count"))?;
                let lost = connector > 0 && !rows.codes.contains("\"connector\"");
                if lost || too_many(live, removed, bound) {
                    return Ok(false);
                }
                let version = tx.all::<NewVersion>((rows.count,)).await?;
                let (version,) = *version.first().ok_or(Fault::Damaged("version"))?;
                tx.run::<UpsertBillers>((&rows.billers, version)).await?;
                tx.run::<StopMissing>((&rows.codes,)).await?;
                tx.run::<RestoreReturned>((version,)).await?;
                tx.run::<UpsertProducts>((&rows.products, version)).await?;
                tx.run::<WithdrawMissing>((version,)).await?;
                Ok(true)
            })
        })
        .await
    }

    /// Imports the catalogue if `payment.catalogueRefresh` has passed since the last version.
    /// To be called by a timer; true where a new version took effect.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn refresh_catalogue(
        &self,
        ctx: &mut Context,
    ) -> Result<bool, kit_contract::Refusal<PaymentError>> {
        let rules = self.rules();
        let every = i64::try_from(rules.catalogue_refresh.as_secs()).unwrap_or(i64::MAX);
        self.boundaries.step_boundary(Boundary::new(
            "payment.ImportCatalogue",
            "refresh_catalogue",
            Moment::BeforeChange,
        ));
        let fresh = ctx
            .transaction_boxed(Cause::operation("payment.ImportCatalogue"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<Refreshed>((every,)).await?) })
            })
            .await?;
        if fresh.first().is_some_and(|(fresh,)| *fresh) {
            return Ok(false);
        }
        let new_id = || BillerId::new(&*self.clock, &*self.random);
        let found = match self.listed().await {
            Ok((listed, products)) => rows(&listed, &products, &rules, new_id),
            Err(alert) => Err(alert),
        };
        let rows = match found {
            Ok(rows) => rows,
            Err(alert) => {
                let alert = match alert {
                    "catalogue_import_failed" | "catalogue_import_empty_or_too_large" => alert,
                    _ => "catalogue_import_faulty",
                };
                self.outside.alert(alert).await;
                return Ok(false);
            }
        };
        let stored = self.store(ctx, &rows, &rules).await?;
        if !stored {
            self.outside
                .alert("catalogue_import_removes_too_many")
                .await;
        }
        Ok(stored)
    }
}
