// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A coupon on the review sheet (`MKT-091`, `MKT-092`). The code leaves this program only as
//! its keyed hash; failures are counted and the discount is computed in the database.

use kit_contract::Token;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use kit_money::Money;

use crate::queries::TryCoupon;
use crate::{Fault, MarketError, MarketModule};

/// The discount of a code and the hash under which the request keeps it.
pub(crate) struct Discount {
    pub(crate) minor: i64,
    pub(crate) hash: Option<String>,
}

impl MarketModule {
    pub(crate) async fn discount(
        &self,
        ctx: &mut Context,
        person: PartyId,
        partner: &str,
        amount: Money,
        code: Option<&Token>,
    ) -> Result<Discount, Fault> {
        let Some(code) = code else {
            return Ok(Discount {
                minor: 0,
                hash: None,
            });
        };
        self.boundaries.step_boundary(Boundary::new(
            "market.PreparePayment",
            "code_hash",
            Moment::BeforeSending,
        ));
        let hash = self.outside.keyed_hash(code.as_str()).await?;
        let hash = hash.as_str().to_owned();
        let party = person.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.PreparePayment",
            "coupon",
            Moment::BeforeChange,
        ));
        // A transaction of its own: a counted failure stays although the call is refused.
        let row = ctx
            .transaction_boxed(Cause::operation("market.PreparePayment"), |tx| {
                let (hash, party) = (&hash, &party);
                Box::pin(async move {
                    let params = (
                        &**party,
                        &**hash,
                        partner,
                        amount.minor_units(),
                        amount.currency().code(),
                        i64::from(self.settings.coupon_attempts),
                    );
                    Ok::<_, Fault>(tx.optional::<TryCoupon>(params).await?)
                })
            })
            .await?;
        match row.ok_or(Fault::Damaged("coupon"))? {
            (outcome, Some(minor)) if outcome == "OK" => Ok(Discount {
                minor,
                hash: Some(hash),
            }),
            (outcome, _) if outcome == "ATTEMPTS" => Err(MarketError::CouponAttempts.into()),
            (outcome, _) if outcome == "NOT_AVAILABLE" => {
                Err(MarketError::OfferNotAvailable.into())
            }
            _ => Err(MarketError::CouponInvalid.into()),
        }
    }
}
