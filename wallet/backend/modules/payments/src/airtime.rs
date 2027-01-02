// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `payment.PrepareAirtime` (PMT-050 to PMT-053): a top-up of the own or another number.
//! The operator is the one that `biller` names, price and validity are those of the
//! catalogue, and the same top-up is not prepared again while one is open.

use kit_contract::{Admitted, Code, UuidText};
use kit_db::{Context, Digest};
use kit_money::{Currency, Money};

use crate::biller::Biller;
use crate::check::stored;
use crate::fault::{Fault, invalid};
use crate::fields::mask;
use crate::module::{PaymentModule, Reading};
use crate::once::Once;
use crate::outlet::Buyer;
use crate::pay::{Plan, allowed};
use crate::ports::Outside;
use crate::queries::{BillerOfOperator, ProductById};
use crate::records::code;
use crate::saved::number;
use crate::{PaymentError, PaymentKind, PrepareAirtimeRequest, PrepareAirtimeResponse, op};

const NAME: &str = "payment.PrepareAirtime";

/// What is bought: the biller of the operator, the product where it is a bundle, the price.
struct Offer {
    biller: Biller,
    product: Option<String>,
    amount: Money,
}

impl<O: Outside> PaymentModule<O> {
    async fn biller_of_operator(
        &self,
        ctx: &mut Context,
        operator: &str,
        kind: PaymentKind,
    ) -> Result<Option<Biller>, Fault> {
        let kind = kind.code();
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<BillerOfOperator>((operator, kind)).await?;
                    Ok::<_, Fault>(found)
                })
            })
            .await?;
        let Some((id,)) = found else {
            return Ok(None);
        };
        let id = id.parse().map_err(|_| Fault::Damaged("biller"))?;
        self.biller_of(ctx, id).await.map(Some)
    }

    /// A bundle of the catalogue at the price that was shown; anything else gets the offer
    /// of now (PMT-051).
    async fn bundle(
        &self,
        ctx: &mut Context,
        operator: &str,
        product: &Code,
        shown: Money,
    ) -> Result<Offer, Fault> {
        let id = product.as_str();
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ProductById>((id,)).await?) })
            })
            .await?;
        let changed = |price| Fault::Own(PaymentError::ProductChanged { price });
        let (biller, price, currency, state) = found.ok_or_else(|| changed(None))?;
        if state != "offered" {
            return Err(changed(None));
        }
        let price = stored(&currency, price)?;
        let biller = biller.parse().map_err(|_| Fault::Damaged("biller"))?;
        let biller = self.biller_of(ctx, biller).await?;
        let kind = matches!(biller.shown.kind, PaymentKind::Airtime | PaymentKind::Data);
        if !kind || biller.external_code != operator {
            return Err(PaymentError::OperatorNotFound.into());
        }
        if price != shown {
            return Err(changed(Some(price)));
        }
        Ok(Offer {
            biller,
            product: Some(id.to_owned()),
            amount: price,
        })
    }

    async fn offer(
        &self,
        ctx: &mut Context,
        operator: &str,
        request: &PrepareAirtimeRequest,
    ) -> Result<Offer, Fault> {
        if let Some(product) = &request.product_id {
            if request.amount.is_some() {
                return Err(invalid("amount"));
            }
            let shown = request.price.ok_or_else(|| invalid("price"))?;
            return self.bundle(ctx, operator, product, shown).await;
        }
        let amount = request.amount.ok_or_else(|| invalid("amount"))?;
        let biller = self.biller_of_operator(ctx, operator, PaymentKind::Airtime);
        let biller = biller.await?.ok_or(PaymentError::OperatorNotFound)?;
        let currency = Currency::parse(&biller.currency).map_err(|_| Fault::Damaged("currency"))?;
        allowed(&biller, currency, None, amount)?;
        Ok(Offer {
            biller,
            product: None,
            amount,
        })
    }

    /// Whether the number is one of the verified numbers of the customer. At an outlet somebody
    /// else pays, so no number counts as the own one there.
    async fn own_number(&self, buyer: &Buyer, phone: &str) -> Result<bool, Fault> {
        if buyer.seat.is_some() {
            return Ok(false);
        }
        Ok(self.outside.own_number(&buyer.party, phone).await?)
    }

    /// The hash of one top-up: party, number, amount and bundle.
    fn top_up_key(&self, party: &str, phone: &str, offer: &Offer) -> Digest {
        let amount = offer.amount.minor_units().to_be_bytes();
        let product = offer.product.as_deref().unwrap_or_default();
        let hashed: [&[u8]; 4] = [
            party.as_bytes(),
            phone.as_bytes(),
            &amount,
            product.as_bytes(),
        ];
        Digest::new(self.keys.hash("top up", &hashed))
    }

    pub(crate) async fn prepare_the_top_up(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareAirtime>,
        request: PrepareAirtimeRequest,
    ) -> Result<PrepareAirtimeResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request)?;
        let phone = number(request.number.reveal_for(&Reading).as_str())?;
        let outlet = (request.counter.as_ref(), true);
        let buyer = self.buyer(admitted, &once, outlet, &request.source).await?;
        let party = buyer.party.as_str();
        if let Some(first) = self.begin(ctx, &once, NAME).await? {
            let (quote, _, biller) = self
                .again(ctx, admitted, &once, &buyer, &first, &request.source)
                .await?;
            self.record_service(&once, outlet, &quote).await?;
            let biller = biller.parse().map_err(|_| Fault::Damaged("biller"))?;
            let biller = self.biller_of(ctx, biller).await?;
            return Ok(PrepareAirtimeResponse {
                purchase_id: UuidText::parse(&first).map_err(|_| Fault::Damaged("purchase"))?,
                quote,
                operator_code: code(&biller.external_code)?,
                own_number: self.own_number(&buyer, phone).await?,
            });
        }
        let own = self.own_number(&buyer, phone).await?;
        if !own && !request.irreversible_confirmed {
            return Err(PaymentError::IrreversibleConfirmation.into());
        }
        let currency = match &buyer.seat {
            None => Some(self.own_source(party, &request.source).await?),
            // The currency of a float is the one of the quote; the outlet checks it.
            Some(_) => None,
        };
        self.count_check(ctx, &buyer.person, once.derive(&self.keys, "check"))
            .await?;
        let operator = self.operator(phone).await?;
        let offer = self.offer(ctx, &operator, &request).await?;
        if currency.is_some_and(|own| offer.amount.currency() != own) {
            return Err(invalid("source"));
        }
        let key = once.derive(&self.keys, "number");
        let held = self.outside.put_reference(party, phone, key).await?;
        let plan = Plan {
            kind: offer.biller.shown.kind,
            biller: offer.biller.shown.biller_id.to_string(),
            bill_key: self.top_up_key(party, phone, &offer),
            target_hash: self.number_hash(party, phone),
            target_masked: mask(phone),
            target_ref: held,
            product: offer.product,
            lookup: None,
            numbered: false,
            partial: false,
            amount: offer.amount,
            party: party.to_owned(),
            seat: buyer.seat.clone(),
            asked_by: buyer.seat.is_some().then(|| buyer.person.clone()),
        };
        let (purchase_id, quote) = self
            .hold(ctx, admitted, &once, NAME, &request.source, &plan)
            .await?;
        self.record_service(&once, outlet, &quote).await?;
        Ok(PrepareAirtimeResponse {
            purchase_id,
            quote,
            operator_code: code(&operator)?,
            own_number: own,
        })
    }
}
