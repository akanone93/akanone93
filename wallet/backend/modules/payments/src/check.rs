// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `payment.GetBill` and `ReportBillMismatch` (PMT-010 to PMT-016): a reference is checked
//! with the biller before anything is prepared. A biller that does not answer, or answers
//! about something else, gives nothing to pay.

use core::future::Future;

use kit_contract::{Admitted, Wire};
use kit_db::{Cause, Context, Digest, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{BillerId, CalendarDate};
use kit_money::Money;
use serde_json::{Value, json};

use crate::biller::{Biller, load};
use crate::fault::{Fault, not_found};
use crate::fields::{Reference, mask_name, reference};
use crate::module::{PaymentModule, customer};
use crate::once::{Once, answer};
use crate::outlet::asker;
use crate::ports::{Answered, Bill, BillFound, Outside, Rules};
use crate::queries::{CountCheck, InsertLookup, InsertMismatch, LookupOf};
use crate::records::{row, uuid};
use crate::{
    GetBillRequest, GetBillResponse, PaymentBillMismatchReported, PaymentBillerState, PaymentError,
    PaymentEvent, PaymentKind, ReportBillMismatchRequest, ReportBillMismatchResponse, op,
};

const NAME: &str = "payment.GetBill";

/// A biller that a reference can be paid to.
pub(crate) fn payable(biller: &Biller) -> Result<(), PaymentError> {
    let kind = matches!(biller.shown.kind, PaymentKind::Bill | PaymentKind::Prepaid);
    (kind && biller.shown.state != PaymentBillerState::Stopped)
        .then_some(())
        .ok_or(PaymentError::BillerNotAvailable)
}

/// The answer of a biller within `payment.lookupTimeout`; none, late or no, is no answer.
pub(crate) async fn within<T>(
    rules: &Rules,
    call: impl Future<Output = Answered<T>>,
) -> Result<T, Fault> {
    let done = tokio::time::timeout(rules.lookup_timeout, call).await;
    let answered = done.ok().and_then(Result::ok);
    answered.ok_or(Fault::Own(PaymentError::BillerNoAnswer))
}

/// The bill of exactly this reference, in the currency of the biller, with an amount and a
/// form that a payment can have. Anything else is no answer.
pub(crate) fn due(found: &BillFound, asked: &str, biller: &Biller) -> Result<Bill, Fault> {
    let bill = match found {
        BillFound::Unknown => return Err(PaymentError::ReferenceUnknown.into()),
        BillFound::NothingDue => return Err(PaymentError::NothingToPay.into()),
        BillFound::Due(bill) => bill.clone(),
    };
    let amount = bill.amount_due;
    let number = bill.bill_no.as_deref();
    let fits = bill.reference == asked
        && amount.currency().code() == biller.currency
        && amount.minor_units() >= 0
        && number.is_none_or(|n| kit_contract::Token::parse(n).is_ok())
        && bill
            .due_date
            .as_deref()
            .is_none_or(|d| CalendarDate::parse(d).is_ok());
    if !fits {
        return Err(PaymentError::BillerNoAnswer.into());
    }
    if amount.minor_units() == 0 {
        return Err(PaymentError::NothingToPay.into());
    }
    Ok(bill)
}

/// What the biller told about a reference.
struct Read {
    name_masked: Option<String>,
    bill: Option<Bill>,
}

fn response(
    biller: &Biller,
    lookup: &str,
    reference: &Reference,
    read: &Read,
    (checked_at, expires_at): (String, String),
) -> Result<GetBillResponse, Fault> {
    let bill = read.bill.as_ref();
    let mut fields = serde_json::Map::new();
    let mut set = |name: &str, value: Value| {
        if !value.is_null() && value != Value::Bool(false) {
            fields.insert(name.to_owned(), value);
        }
    };
    set("lookupId", json!(lookup));
    set("billerId", json!(biller.shown.biller_id.to_string()));
    set("referenceMasked", json!(reference.masked));
    set("customerNameMasked", json!(read.name_masked));
    set("billNo", json!(bill.and_then(|b| b.bill_no.as_deref())));
    set(
        "amountDue",
        bill.map_or(Value::Null, |b| b.amount_due.write()),
    );
    set("dueDate", json!(bill.and_then(|b| b.due_date.as_deref())));
    set("checkedAt", json!(checked_at));
    set("expiresAt", json!(expires_at));
    set("nameConfirmationNeeded", json!(read.name_masked.is_some()));
    let disturbed = biller.shown.state == PaymentBillerState::Disturbed;
    set("disturbed", json!(disturbed));
    let value = json!({"bill": fields});
    GetBillResponse::accept(value).map_err(|_| Fault::Damaged("bill"))
}

impl<O: Outside> PaymentModule<O> {
    pub(crate) async fn biller_of(&self, ctx: &mut Context, id: BillerId) -> Result<Biller, Fault> {
        let id = id.to_string();
        let id = id.as_str();
        ctx.read_boxed(|rx| Box::pin(async move { load(rx, id).await }))
            .await
    }

    /// Counts a check against `payment.lookupLimit`, once for each request.
    pub(crate) async fn count_check(
        &self,
        ctx: &mut Context,
        party: &str,
        key: [u8; 16],
    ) -> Result<(), Fault> {
        let limit = i32::try_from(self.rules().lookups_per_hour).unwrap_or(0);
        let key = kit_db::RowId::new(key);
        self.boundaries.step_boundary(Boundary::new(
            "payment.CountCheck",
            "count_check",
            Moment::BeforeChange,
        ));
        let allowed = ctx
            .transaction_boxed(Cause::operation("payment.CountCheck"), |tx| {
                Box::pin(async move {
                    let counted = tx.all::<CountCheck>((party, key, limit)).await?;
                    Ok::<_, Fault>(counted.first().is_some_and(|(allowed,)| *allowed))
                })
            })
            .await?;
        allowed
            .then_some(())
            .ok_or(Fault::Own(PaymentError::TooManyChecks))
    }

    async fn ask(&self, biller: &Biller, reference: &Reference) -> Result<Read, Fault> {
        let rules = self.rules();
        let (code, whole) = (biller.external_code.as_str(), reference.whole.as_str());
        let holder = within(&rules, self.outside.validate_reference(code, whole)).await?;
        let holder = holder.ok_or(PaymentError::ReferenceUnknown)?;
        if holder.reference != whole {
            return Err(PaymentError::BillerNoAnswer.into());
        }
        let bill = if biller.shown.reads_bill {
            let found = within(&rules, self.outside.get_bill(code, whole)).await?;
            Some(due(&found, whole, biller)?)
        } else {
            None
        };
        Ok(Read {
            name_masked: holder.name.as_deref().and_then(mask_name),
            bill,
        })
    }

    pub(crate) async fn check_bill(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetBill>,
        request: GetBillRequest,
    ) -> Result<GetBillResponse, Fault> {
        let party = asker(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, NAME).await? {
            return answer(&first);
        }
        let biller = self.biller_of(ctx, request.biller_id).await?;
        payable(&biller)?;
        let reference = reference(&biller.shown.fields, &request.values)?;
        let key = once.derive(&self.keys, "check");
        self.count_check(ctx, &party, key).await?;
        let read = self.ask(&biller, &reference).await?;
        let key = once.derive(&self.keys, "reference");
        let stored = self.outside.put_reference(&party, &reference.whole, key);
        let held = stored.await?;
        let lookup = uuid(once.derive(&self.keys, "lookup"))?;
        self.store_lookup(
            ctx,
            &once,
            &party,
            &biller,
            &reference,
            &read,
            (held, lookup),
        )
        .await
    }

    /// The hash by which a reference of a biller is found again.
    pub(crate) fn reference_hash(&self, biller: &str, identity: &str) -> Digest {
        let parts: [&[u8]; 2] = [biller.as_bytes(), identity.as_bytes()];
        Digest::new(self.keys.hash("reference", &parts))
    }

    #[expect(clippy::too_many_arguments, reason = "one row of one check")]
    async fn store_lookup(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: &str,
        biller: &Biller,
        reference: &Reference,
        read: &Read,
        ids: (String, kit_contract::UuidText),
    ) -> Result<GetBillResponse, Fault> {
        let (held, lookup) = ids;
        let id = biller.shown.biller_id.to_string();
        let hash = self.reference_hash(&id, &reference.identity);
        let lifetime = i64::try_from(self.rules().bill_lifetime.as_secs()).unwrap_or(0);
        let (id, held, lookup) = (id.as_str(), held.as_str(), lookup.as_str());
        self.boundaries
            .step_boundary(Boundary::new(NAME, "store_lookup", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move {
                if let Some(first) = once.claim(tx).await? {
                    return answer(&first);
                }
                let bill = read.bill.as_ref();
                let params = (
                    row(lookup)?,
                    party,
                    id,
                    biller.version,
                    held,
                    hash,
                    reference.masked.as_str(),
                    read.name_masked.as_deref(),
                    bill.and_then(|b| b.bill_no.as_deref()),
                    bill.map(|b| b.amount_due.minor_units()),
                    biller.currency.as_str(),
                    bill.and_then(|b| b.due_date.as_deref()),
                    lifetime,
                );
                let times = tx.all::<InsertLookup>(params).await?;
                let times = times.into_iter().next().ok_or(Fault::Damaged("lookup"))?;
                let response = response(biller, lookup, reference, read, times)?;
                let kept = once.keep(tx, &response.write().to_string()).await?;
                answer(&kept)
            })
        })
        .await
    }

    pub(crate) async fn report_mismatch(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReportBillMismatch>,
        request: ReportBillMismatchRequest,
    ) -> Result<ReportBillMismatchResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = once.take(tx).await? {
            return answer(&first);
        }
        let lookup = row(request.lookup_id.as_str())?;
        let found = tx.all::<LookupOf>((lookup, &party)).await?;
        let (biller, ..) = found.into_iter().next().ok_or_else(not_found)?;
        let added = tx
            .run::<InsertMismatch>((lookup, request.wrong.code()))
            .await?;
        if added > 0 {
            let event = PaymentEvent::BillMismatchReported(PaymentBillMismatchReported {
                lookup_id: request.lookup_id.clone(),
                biller_id: BillerId::parse(&biller).map_err(|_| Fault::Damaged("biller"))?,
            });
            kit_events::write(tx, request.lookup_id.as_str(), &event).await?;
        }
        let response = ReportBillMismatchResponse {
            lookup_id: request.lookup_id,
        };
        once.keep(tx, &response.write().to_string()).await?;
        Ok(response)
    }
}

/// The money of a stored amount.
pub(crate) fn stored(currency: &str, minor_units: i64) -> Result<Money, Fault> {
    let currency = kit_money::Currency::parse(currency).map_err(|_| Fault::Damaged("currency"))?;
    Ok(Money::new(currency, minor_units))
}
