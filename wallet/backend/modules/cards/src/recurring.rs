// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Shops that store the card (`CRD-067`).

use kit_contract::Admitted;
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use serde_json::{Value, json};

use crate::life::own;
use crate::module::{CardModule, clean, person, transaction};
use crate::policy::{controls_view, settle, sorted};
use crate::queries::Recurring;
use crate::store::{Fault, Once, controls, message, moment, save, save_controls, tell};
use crate::{
    BlockMerchantRequest, BlockMerchantResponse, CardEvent, ListRecurringRequest,
    ListRecurringResponse, op,
};

/// The most shops that one card blocks.
const MOST_SHOPS: usize = 200;

impl CardModule {
    pub(crate) async fn recurring(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListRecurring>,
        request: ListRecurringRequest,
    ) -> Result<ListRecurringResponse, Fault> {
        person(admitted)?;
        let card = request.card_id;
        let found = transaction(&self.boundaries, ctx, "card.ListRecurring", move |tx| {
            Box::pin(async move {
                let row = own(tx, admitted, card).await?;
                Ok(tx.all::<Recurring>((&row.id,)).await?)
            })
        })
        .await?;
        let mut entries: Vec<Value> = Vec::new();
        for (shop, name, category, country, currency, minor, last, earlier) in found {
            // As long after the last one as that one was after the one before.
            let next = last.saturating_add(last.saturating_sub(earlier));
            let next = moment(next)?;
            entries.push(json!({
                "merchantRef": shop, "name": name, "category": category, "country": country,
                "nextAmount": { "currencyCode": currency, "minorUnits": minor.to_string() },
                "nextDate": next.get(..10),
            }));
        }
        message(json!({ "entries": entries, "asOf": moment(self.now_ms())? }))
    }

    pub(crate) async fn block_shop(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::BlockMerchant>,
        request: BlockMerchantRequest,
    ) -> Result<BlockMerchantResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        person(admitted)?;
        if let Some(first) = once.answered(tx).await? {
            return Ok(first);
        }
        let mut row = own(tx, admitted, request.card_id).await?;
        let mut control = controls(tx, &row.id).await?;
        settle(&mut control, self.now_ms());
        let shop = request.merchant_ref.as_str().to_owned();
        if !control.merchants.contains(&shop) {
            if control.merchants.len() >= MOST_SHOPS {
                return Err(GeneralError::InvalidRequest {
                    field: "merchant_ref",
                }
                .into());
            }
            control.merchants.push(shop);
            control.merchants = sorted(core::mem::take(&mut control.merchants));
            save_controls(tx, &row.id, &control).await?;
            if row.processor_ref.is_some() {
                row.controls_unsent = true;
                row = save(tx, &row).await?;
            }
            let who = if row.controller.is_some() {
                "guardian"
            } else {
                "holder"
            };
            let data = json!({ "cardId": row.id, "controlCodes": ["merchants"], "who": who });
            tell(tx, &row.id, CardEvent::ControlsChanged, data).await?;
        }
        let view = controls_view(&row, &control, self.maximum_of(&row))?;
        once.answer(tx, message(json!({ "controls": view }))?).await
    }
}
