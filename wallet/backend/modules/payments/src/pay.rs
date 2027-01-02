// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `payment.PrepareBill` (PMT-020 to PMT-022): the quote of movement for a checked bill, and
//! the row that holds the bill back from a second payment. Nothing is submitted or booked.

use kit_contract::{Admitted, Channel, Declared};
use kit_db::{Cause, Context, Digest, RowId};
use kit_flow::{Boundary, Moment};
use kit_money::{Currency, Money};

use crate::biller::Biller;
use crate::check::{due, payable, within};
use crate::fault::{Fault, invalid, not_found};
use crate::module::PaymentModule;
use crate::once::Once;
use crate::outlet::{Buyer, Seat};
use crate::ports::{Outside, QuoteAsk, Quoted};
use crate::queries::{BillState, ExpiredOfBill, InsertPurchase, LookupOf, MarkUssd, PurchaseById};
use crate::records::{row, uuid};
use crate::{
    PaymentError, PaymentKind, PaymentQuote, PaymentSource, PrepareBillRequest,
    PrepareBillResponse, op,
};

const NAME: &str = "payment.PrepareBill";

/// The movement type and the act of what is bought.
pub(crate) const fn movement_of(kind: PaymentKind) -> (&'static str, &'static str) {
    match kind {
        PaymentKind::Bill => ("bill_payment", "payment_bill"),
        PaymentKind::Prepaid => ("prepaid_purchase", "payment_bill"),
        PaymentKind::Merchant => ("merchant_payment", "payment_shop"),
        _ => ("airtime_purchase", "payment_airtime"),
    }
}

/// Whether the call came over USSD: its result is then sent by message (PMT-071).
pub(crate) fn over_ussd<D: Declared>(admitted: &Admitted<D>) -> bool {
    admitted.principal().channel() == Channel::Ussd
}

/// What is about to be paid, and what keeps it apart from a second payment of the same.
pub(crate) struct Plan {
    pub(crate) party: String,
    pub(crate) kind: PaymentKind,
    pub(crate) biller: String,
    pub(crate) product: Option<String>,
    pub(crate) lookup: Option<RowId>,
    pub(crate) target_ref: String,
    pub(crate) target_hash: Digest,
    pub(crate) target_masked: String,
    pub(crate) bill_key: Digest,
    pub(crate) numbered: bool,
    pub(crate) partial: bool,
    pub(crate) amount: Money,
    /// The outlet whose float pays.
    pub(crate) seat: Option<Seat>,
    /// Who asked at the outlet; otherwise the payer did.
    pub(crate) asked_by: Option<String>,
}

impl Plan {
    fn ask(&self, source: &PaymentSource, purchase: &str) -> QuoteAsk {
        QuoteAsk {
            movement_type: movement_of(self.kind).0,
            source: source.clone(),
            biller_id: self.biller.clone(),
            target_ref: self.target_ref.clone(),
            purchase_id: purchase.to_owned(),
            amount: self.amount,
            tip: None,
            shop: None,
            counter: self.seat.clone(),
        }
    }
}

/// Whether the quote of movement is the one that was asked for.
pub(crate) fn verify(quoted: &Quoted, ask: &QuoteAsk) -> Result<(), Fault> {
    let quote = &quoted.quote;
    let (currency, asked) = (ask.amount.currency(), ask.amount.minor_units());
    let act = match ask.movement_type {
        "airtime_purchase" => "payment_airtime",
        "merchant_payment" => "payment_shop",
        _ => "payment_bill",
    };
    let same = quoted.source == ask.source
        && quoted.biller_id == ask.biller_id
        && quoted.shop == ask.shop
        && quoted.tip == ask.tip
        && quote.movement_type.as_str() == ask.movement_type
        && quote.amount == ask.amount;
    // Nothing leaves the source that the quote does not name as its amount or its charge.
    let own = quote
        .charges
        .iter()
        .filter(|c| c.payer.as_str() == "source");
    let mut charges = own.map(|c| c.amount.minor_units());
    let named = charges.try_fold(asked, i64::checked_add);
    let sums = quote.total.currency() == currency
        && quote.total.minor_units() >= asked
        && named.is_some_and(|named| quote.total.minor_units() <= named)
        && quote.received.currency() == currency
        && (1..=asked).contains(&quote.received.minor_units())
        && quote
            .charges
            .iter()
            .all(|c| c.amount.currency() == currency && c.amount.minor_units() >= 0);
    let shown = quote
        .content
        .as_ref()
        .is_some_and(|content| content.act.as_str() == act && content.r#ref == quote.quote_id);
    (same && sums && shown)
        .then_some(())
        .ok_or(Fault::Damaged("quote"))
}

/// The amount of a payment within the rule of the biller (PMT-021).
pub(crate) fn allowed(
    biller: &Biller,
    currency: Currency,
    due: Option<i64>,
    amount: Money,
) -> Result<(), Fault> {
    let least = due
        .filter(|_| !biller.partial)
        .into_iter()
        .chain(biller.minimum)
        .max();
    let most = due
        .filter(|_| !biller.overpay)
        .into_iter()
        .chain(biller.maximum)
        .min();
    let units = amount.minor_units();
    let fits = amount.currency() == currency
        && units > 0
        && least.is_none_or(|l| units >= l)
        && most.is_none_or(|m| units <= m);
    let bound = |units: Option<i64>| units.map(|u| Money::new(currency, u));
    fits.then_some(()).ok_or_else(|| {
        Fault::Own(PaymentError::AmountNotAllowed {
            minimum: bound(least),
            maximum: bound(most),
        })
    })
}

impl<O: Outside> PaymentModule<O> {
    /// The quote of the plan, checked.
    pub(crate) async fn quote_of<D: Declared>(
        &self,
        admitted: &Admitted<D>,
        once: &Once,
        ask: &QuoteAsk,
    ) -> Result<PaymentQuote, Fault> {
        let key = once.derive(&self.keys, "quote");
        let quoted = self.outside.quote(admitted, key, ask).await?;
        verify(&quoted, ask)?;
        Ok(quoted.quote)
    }

    /// Frees a bill whose earlier quote ended without a movement, then asks whether it is free.
    pub(crate) async fn free(&self, ctx: &mut Context, plan: &Plan) -> Result<(), Fault> {
        let key = plan.bill_key;
        let ended = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ExpiredOfBill>((key,)).await?) })
            })
            .await?;
        for (quote,) in ended {
            self.settle_quote(ctx, &quote).await?;
        }
        self.boundaries
            .step_boundary(Boundary::new(NAME, "free", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move { judge(tx, plan).await })
        })
        .await
    }

    /// The same request again: movement gives the same quote for the same key.
    pub(crate) async fn again<D: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<D>,
        once: &Once,
        buyer: &Buyer,
        purchase: &str,
        source: &PaymentSource,
    ) -> Result<(PaymentQuote, PaymentKind, String), Fault> {
        let (id, party) = (row(purchase)?, buyer.party.as_str());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { Ok::<_, Fault>(rx.optional::<PurchaseById>((id, party)).await?) },
                )
            })
            .await?;
        let (kind, biller, target_ref, quote_id, amount, currency, ..) =
            found.ok_or(Fault::Damaged("purchase"))?;
        let kind = PaymentKind::of(&kind).ok_or(Fault::Damaged("kind"))?;
        let ask = QuoteAsk {
            movement_type: movement_of(kind).0,
            source: source.clone(),
            biller_id: biller.clone(),
            target_ref,
            purchase_id: purchase.to_owned(),
            amount: crate::check::stored(&currency, amount)?,
            tip: None,
            shop: None,
            counter: buyer.seat.clone(),
        };
        let quote = self.quote_of(admitted, once, &ask).await?;
        if quote.quote_id.to_string() != quote_id {
            return Err(Fault::Damaged("quote"));
        }
        Ok((quote, kind, biller))
    }

    /// Asks movement for the quote and holds the bill, in one row (§3.2). The answer of the
    /// request is kept with the row.
    pub(crate) async fn hold<D: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<D>,
        once: &Once,
        name: &'static str,
        source: &PaymentSource,
        plan: &Plan,
    ) -> Result<(kit_contract::UuidText, PaymentQuote), Fault> {
        // A twin of this request may hold the bill by now: then it is ours, not another's.
        if let Err(fault) = self.free(ctx, plan).await
            && self.begin(ctx, once, name).await?.is_none()
        {
            return Err(fault);
        }
        let purchase = uuid(once.derive(&self.keys, "purchase"))?;
        let ask = plan.ask(source, purchase.as_str());
        let quote = self.quote_of(admitted, once, &ask).await?;
        let id = purchase.as_str();
        let held = &quote;
        let ussd = over_ussd(admitted);
        self.boundaries
            .step_boundary(Boundary::new(name, "hold", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(name), |tx| {
            Box::pin(async move {
                if once.claim(tx).await?.is_some() {
                    return Ok(());
                }
                judge(tx, plan).await?;
                let expires = held.expires_at.to_string();
                let quote_id = held.quote_id.to_string();
                let params = (
                    row(id)?,
                    plan.party.as_str(),
                    plan.kind.code(),
                    plan.biller.as_str(),
                    plan.product.as_deref(),
                    plan.lookup,
                    plan.target_ref.as_str(),
                    plan.target_hash,
                    plan.target_masked.as_str(),
                    plan.bill_key,
                    plan.numbered,
                    plan.amount.minor_units(),
                    quote_id.as_str(),
                    expires.as_str(),
                    plan.amount.currency().code(),
                    plan.asked_by.as_deref(),
                );
                if tx.run::<InsertPurchase>(params).await? != 1 {
                    return Err(Fault::Damaged("purchase"));
                }
                if ussd {
                    tx.run::<MarkUssd>((row(id)?,)).await?;
                }
                once.keep(tx, id).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok((purchase, quote))
    }

    /// The currency of a source, which has to be the party's own.
    pub(crate) async fn own_source(
        &self,
        party: &str,
        source: &PaymentSource,
    ) -> Result<Currency, Fault> {
        let found = self.outside.source_currency(party, source).await?;
        found.ok_or_else(not_found)
    }

    pub(crate) async fn prepare_the_bill(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareBill>,
        request: PrepareBillRequest,
    ) -> Result<PrepareBillResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request)?;
        let outlet = (request.counter.as_ref(), false);
        let buyer = self.buyer(admitted, &once, outlet, &request.source).await?;
        if let Some(first) = self.begin(ctx, &once, NAME).await? {
            let source = &request.source;
            let (quote, ..) = self
                .again(ctx, admitted, &once, &buyer, &first, source)
                .await?;
            self.record_service(&once, outlet, &quote).await?;
            let purchase_id = kit_contract::UuidText::parse(&first);
            let purchase_id = purchase_id.map_err(|_| Fault::Damaged("purchase"))?;
            return Ok(PrepareBillResponse { purchase_id, quote });
        }
        let lookup = row(request.lookup_id.as_str())?;
        let found = self.lookup(ctx, lookup, &buyer.person).await?;
        let biller = self.biller_of(ctx, found.biller.parse().map_err(|_| invalid("biller"))?);
        let biller = biller.await?;
        payable(&biller)?;
        // What is bought in advance is a code, which would go to the outlet and not to the payer.
        if buyer.seat.is_some() && biller.shown.kind != PaymentKind::Bill {
            return Err(invalid("lookup_id"));
        }
        if found.name_masked.is_some() && !request.name_confirmed {
            return Err(PaymentError::ConfirmationNeeded.into());
        }
        let currency = crate::check::stored(&found.currency, 0)?.currency();
        let stated = found.amount_due.map(|units| Money::new(currency, units));
        let amount = request.amount.or(stated).ok_or(invalid("amount"))?;
        allowed(&biller, currency, found.amount_due, amount)?;
        // The currency of a float is the one of the quote; the outlet checks it.
        if buyer.seat.is_none() && self.own_source(&buyer.party, &request.source).await? != currency
        {
            return Err(invalid("source"));
        }
        self.unchanged(&biller, &found).await?;
        let plan = self.bill_plan(buyer, &biller, &found, lookup, amount);
        let (purchase_id, quote) = self
            .hold(ctx, admitted, &once, NAME, &request.source, &plan)
            .await?;
        self.record_service(&once, outlet, &quote).await?;
        Ok(PrepareBillResponse { purchase_id, quote })
    }

    async fn lookup(&self, ctx: &mut Context, id: RowId, party: &str) -> Result<Lookup, Fault> {
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<LookupOf>((id, party)).await?) })
            })
            .await?;
        let (
            biller,
            reference_ref,
            hash,
            masked,
            name_masked,
            bill_no,
            amount_due,
            currency,
            due_date,
            current,
        ) = found.ok_or(Fault::Own(PaymentError::BillCheckExpired))?;
        if !current {
            return Err(PaymentError::BillCheckExpired.into());
        }
        Ok(Lookup {
            biller,
            reference_ref,
            hash,
            masked,
            name_masked,
            bill_no,
            amount_due,
            currency,
            due_date,
        })
    }

    /// Reads the bill once more: one that was paid or changed since the check is not prepared.
    async fn unchanged(&self, biller: &Biller, found: &Lookup) -> Result<(), Fault> {
        if !biller.shown.reads_bill {
            return Ok(());
        }
        let held = self.outside.reference(&found.reference_ref).await?;
        let whole = held.ok_or(Fault::Damaged("reference"))?;
        let rules = self.rules();
        let code = biller.external_code.as_str();
        let read = within(&rules, self.outside.get_bill(code, &whole)).await?;
        let bill = due(&read, &whole, biller)?;
        let same = bill.bill_no == found.bill_no
            && Some(bill.amount_due.minor_units()) == found.amount_due;
        same.then_some(())
            .ok_or(Fault::Own(PaymentError::BillCheckExpired))
    }

    /// The key of a bill (§2.4): biller, reference and bill number; without a number, due date
    /// and amount.
    pub(crate) fn bill_key(
        &self,
        biller: &str,
        reference: Digest,
        number: Option<&str>,
        due_date: Option<&str>,
        amount: i64,
    ) -> Digest {
        let amount = amount.to_be_bytes();
        let parts: [&[u8]; 4] = match number {
            Some(number) => [
                biller.as_bytes(),
                reference.as_bytes(),
                b"no",
                number.as_bytes(),
            ],
            None => [
                biller.as_bytes(),
                reference.as_bytes(),
                due_date.unwrap_or_default().as_bytes(),
                &amount,
            ],
        };
        Digest::new(self.keys.hash("bill", &parts))
    }

    fn bill_plan(
        &self,
        buyer: Buyer,
        biller: &Biller,
        found: &Lookup,
        lookup: RowId,
        amount: Money,
    ) -> Plan {
        let id = biller.shown.biller_id.to_string();
        let number = found.bill_no.as_deref();
        let stated = found.amount_due.unwrap_or(amount.minor_units());
        let bill_key = self.bill_key(&id, found.hash, number, found.due_date.as_deref(), stated);
        Plan {
            asked_by: buyer.seat.is_some().then_some(buyer.person),
            party: buyer.party,
            seat: buyer.seat,
            kind: biller.shown.kind,
            biller: id,
            product: None,
            lookup: Some(lookup),
            target_ref: found.reference_ref.clone(),
            target_hash: found.hash,
            target_masked: found.masked.clone(),
            bill_key,
            numbered: number.is_some(),
            partial: biller.partial,
            amount,
        }
    }
}

/// A check as it is stored.
struct Lookup {
    biller: String,
    reference_ref: String,
    hash: Digest,
    masked: String,
    name_masked: Option<String>,
    bill_no: Option<String>,
    amount_due: Option<i64>,
    currency: String,
    due_date: Option<String>,
}

/// Refuses a bill that is being paid, was paid, or whose check was used (PMT-022, PMT-014).
pub(crate) async fn judge(tx: &mut kit_db::Tx<'_>, plan: &Plan) -> Result<(), Fault> {
    let params = (
        plan.bill_key,
        plan.party.as_str(),
        plan.numbered,
        plan.partial,
        plan.lookup,
    );
    let word = tx.all::<BillState>(params).await?;
    match word.first().map(|(word,)| word.as_str()) {
        Some("free") => Ok(()),
        Some("busy") => Err(PaymentError::AlreadyBeingPaid.into()),
        Some("paid") => Err(PaymentError::NothingToPay.into()),
        Some("used") => Err(PaymentError::BillCheckExpired.into()),
        _ => Err(Fault::Damaged("bill_state")),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

    mod prop {
        use kit_money::{Currency, Money};
        use proptest::prelude::*;
        use serde_json::json;

        use super::super::allowed;
        use crate::PaymentError;
        use crate::biller::{Biller, view};
        use crate::fault::Fault;

        fn biller(partial: bool, overpay: bool, bounds: (Option<i64>, Option<i64>)) -> Biller {
            let id = "bil_01m8qedc00e008000000000001";
            let details = json!({
                "billerId": id, "source": "PAYMENT_BILLER_SOURCE_CONNECTOR",
                "state": "PAYMENT_BILLER_STATE_ACTIVE", "kind": "PAYMENT_KIND_BILL",
                "category": "water", "region": "north", "names": [], "fields": [],
                "amountRule": {"kind": "PAYMENT_AMOUNT_RULE_KIND_RANGE",
                    "partialAllowed": partial, "overpayAllowed": overpay}, "readsBill": true,
                "returnsToken": false, "returnsOfficialReceipt": false, "nameCheck": false,
            });
            let shown = view(id, &details.to_string(), "connector", "active");
            Biller {
                shown: shown.map_err(|_| "view").unwrap(),
                external_code: "a".to_owned(),
                version: 1,
                currency: "ETB".to_owned(),
                minimum: bounds.0,
                maximum: bounds.1,
                partial,
                overpay,
            }
        }

        proptest! {
            #![proptest_config(ProptestConfig {
                failure_persistence: None, ..ProptestConfig::default()
            })]
            // Verifies: PMT-021.
            #[test]
            fn an_amount_passes_only_within_the_rule_of_the_biller(
                (partial, overpay) in (any::<bool>(), any::<bool>()),
                bounds in (prop::option::of(1..60_i64), prop::option::of(40..99_i64)),
                due in prop::option::of(1..99_i64),
                units in -5..120_i64,
            ) {
                let etb = Currency::parse("ETB").unwrap();
                let biller = biller(partial, overpay, bounds);
                let done = allowed(&biller, etb, due, Money::new(etb, units));
                let wanted = units > 0
                    && bounds.0.is_none_or(|low| units >= low)
                    && bounds.1.is_none_or(|high| units <= high)
                    && due.is_none_or(|due| (partial || units >= due) && (overpay || units <= due));
                prop_assert_eq!(done.is_ok(), wanted);
                if let Err(Fault::Own(PaymentError::AmountNotAllowed { minimum, maximum })) = done {
                    // The range that is told lets through exactly what the rule lets through.
                    let low = minimum.is_none_or(|m| units >= m.minor_units());
                    let high = maximum.is_none_or(|m| units <= m.minor_units());
                    prop_assert!(!(low && high && units > 0));
                }
                let other = Currency::parse("USD").unwrap();
                prop_assert!(allowed(&biller, etb, due, Money::new(other, units)).is_err());
            }
        }
    }
}
