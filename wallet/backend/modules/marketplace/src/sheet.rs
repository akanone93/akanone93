// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The review sheet (`MKT-041` to `MKT-043`): the customer confirms the content made here,
//! never one of the partner or its mini app.

use kit_contract::{Admitted, PersonalText};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{MiniAppId, PartnerId, PartyId, ShopId};
use kit_money::Money;

use crate::coupons::Discount;
use crate::module::session_party;
use crate::once::Once;
use crate::payments::lock;
use crate::queries::{NumberPayer, PaymentParties, ReviewRequest};
use crate::server::letters;
use crate::{
    Fault, MarketError, MarketModule, PreparePaymentRequest, PreparePaymentResponse, Quote,
    QuoteAsk, op,
};

/// What the review sheet needs from others.
struct Sheet {
    partner: PartnerId,
    name: PersonalText,
    amount: Money,
    discount: Discount,
    quote: Quote,
}

impl MarketModule {
    pub(crate) async fn prepare(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PreparePayment>,
        request: &PreparePaymentRequest,
    ) -> Result<PreparePaymentResponse, Fault> {
        let person = session_party(admitted)?;
        let once = Once::of(admitted, request)?;
        let id = request.request_id.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.PreparePayment",
            "gate",
            Moment::BeforeChange,
        ));
        let party = person.to_string();
        let (first, app, partner, amount) = ctx
            .transaction_boxed(Cause::operation("market.PreparePayment"), |tx| {
                let (once, id, party) = (&once, &id, &party);
                Box::pin(async move { self.reviewable(tx, once, id, party, person).await })
            })
            .await?;
        if let Some(mut first) = first {
            first.partner_name = self.name_of_partner(ctx, &partner).await?;
            return Ok(first);
        }
        let sheet = self
            .sheet(ctx, person, (&app, &partner, amount), request)
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "market.PreparePayment",
            "quote",
            Moment::BeforeChange,
        ));
        let number = letters(&*self.random, 26);
        ctx.transaction_boxed(Cause::operation("market.PreparePayment"), |tx| {
            let (once, id, party, sheet, number) = (&once, &id, &party, &sheet, &number);
            Box::pin(async move { self.open_sheet(tx, once, id, party, sheet, number).await })
        })
        .await
    }

    /// The answer of an earlier call with this key, or the request that this person may open.
    async fn reviewable(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        id: &str,
        party: &str,
        person: PartyId,
    ) -> Result<(Option<PreparePaymentResponse>, String, String, Money), Fault> {
        let first = once.first::<PreparePaymentResponse>(tx).await?;
        let found = lock(tx, Some(id), None).await?.ok_or(Fault::not_found())?;
        if first.is_none() {
            if !found.open_to(party) {
                return Err(MarketError::RequestNotPayable.into());
            }
            // The stop of a mini app or partner, and the share of a rollout (MKT-022).
            let app = MiniAppId::parse(&found.app).map_err(|_| Fault::Damaged("mini app"))?;
            self.offered(tx, &app.to_string(), person).await?;
        }
        Ok((first, found.app, found.partner, found.amount))
    }

    async fn name_of_partner(
        &self,
        ctx: &mut Context,
        partner: &str,
    ) -> Result<PersonalText, Fault> {
        let row = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.optional::<PaymentParties>((partner,)).await })
            })
            .await?;
        let (owner, ..) = row.ok_or(Fault::Damaged("partner"))?;
        self.name_of_party(&owner).await
    }

    /// The registered name of an organisation, from `parties` (`MKT-041`).
    async fn name_of_party(&self, party: &str) -> Result<PersonalText, Fault> {
        let party = PartyId::parse(party).map_err(|_| Fault::Damaged("party"))?;
        self.boundaries.step_boundary(Boundary::new(
            "market.PreparePayment",
            "name",
            Moment::BeforeSending,
        ));
        let name = self.outside.registered_name(party).await?;
        name.ok_or(Fault::unavailable())
    }

    async fn sheet(
        &self,
        ctx: &mut Context,
        person: PartyId,
        (app, partner, amount): (&str, &str, Money),
        request: &PreparePaymentRequest,
    ) -> Result<Sheet, Fault> {
        let code = request.coupon_code.as_ref();
        let request = &request.request_id;
        let row = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.optional::<PaymentParties>((partner,)).await })
            })
            .await?;
        let (owner, fee_code, limit) = row.ok_or(Fault::Damaged("partner"))?;
        if limit.is_none_or(|limit| amount.minor_units() > limit) {
            return Err(MarketError::PartnerLimit.into());
        }
        self.may_pay(ctx, person, app).await?;
        let name = self.name_of_party(&owner).await?;
        let partner = PartnerId::parse(partner).map_err(|_| Fault::Damaged("partner"))?;
        let shop = self.shop_of(ctx, partner).await?;
        let discount = self
            .discount(ctx, person, &partner.to_string(), amount, code)
            .await?;
        let total = amount.minor_units().saturating_sub(discount.minor);
        let ask = QuoteAsk {
            request: *request,
            payer: person,
            shop,
            amount: Money::new(amount.currency(), total),
            fee_code: fee_code.ok_or(Fault::Damaged("fee"))?,
        };
        self.boundaries.step_boundary(Boundary::new(
            "market.PreparePayment",
            "quote",
            Moment::BeforeSending,
        ));
        let quote = self.outside.quote(&ask).await?;
        Ok(Sheet {
            partner,
            name,
            amount,
            discount,
            quote,
        })
    }

    /// Age and standing of the customer for this mini app.
    pub(crate) async fn may_pay(
        &self,
        ctx: &mut Context,
        person: PartyId,
        app: &str,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.PreparePayment",
            "age_limit",
            Moment::BeforeChange,
        ));
        let limit = ctx
            .transaction_boxed(Cause::operation("market.PreparePayment"), |tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(self.offered(tx, app, person).await?.age_limit) },
                )
            })
            .await?;
        let limit = u32::try_from(limit).map_err(|_| Fault::Damaged("age limit"))?;
        self.boundaries.step_boundary(Boundary::new(
            "market.PreparePayment",
            "customer",
            Moment::BeforeSending,
        ));
        if limit > 0
            && self
                .outside
                .age(person)
                .await?
                .is_none_or(|age| age < limit)
        {
            return Err(MarketError::AgeLimit.into());
        }
        if !self.outside.in_order(person).await? {
            return Err(Fault::not_allowed());
        }
        Ok(())
    }

    /// The shop of an active partner (`MKT-004`).
    pub(crate) async fn shop_of(
        &self,
        ctx: &mut Context,
        partner: PartnerId,
    ) -> Result<ShopId, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.PreparePayment",
            "destination",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.PreparePayment"), |tx| {
            Box::pin(async move { self.payment_destination(tx, partner).await })
        })
        .await
    }

    async fn open_sheet(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        id: &str,
        party: &str,
        sheet: &Sheet,
        number: &str,
    ) -> Result<PreparePaymentResponse, Fault> {
        if let Some(mut first) = once.first::<PreparePaymentResponse>(tx).await? {
            first.partner_name = sheet.name.clone();
            return Ok(first);
        }
        let found = lock(tx, Some(id), None).await?.ok_or(Fault::not_found())?;
        if !found.open_to(party) || found.amount != sheet.amount {
            return Err(MarketError::RequestNotPayable.into());
        }
        let quote = sheet.quote.id.to_string();
        let until = sheet.quote.expires_at.to_string();
        let (off, hash) = (sheet.discount.minor, sheet.discount.hash.as_deref());
        tx.run::<ReviewRequest>((id, party, &quote, &until, off, hash))
            .await?;
        let partner = sheet.partner.to_string();
        tx.optional::<NumberPayer>((party, &partner, number))
            .await?;
        let amount = sheet.amount;
        let mut answer = PreparePaymentResponse {
            // A name is not kept with the answer; it is asked again.
            partner_name: PersonalText::new("-".to_owned()),
            amount,
            discount: Money::new(amount.currency(), off),
            total: Money::new(amount.currency(), amount.minor_units().saturating_sub(off)),
            quote_id: sheet.quote.id,
        };
        once.keep(tx, &answer).await?;
        answer.partner_name = sheet.name.clone();
        Ok(answer)
    }
}
