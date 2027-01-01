// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money that came in, matching by hand and reminders (BUS-073, BUS-074, BUS-077, BUS-081).

use kit_contract::{Admitted, UuidText};
use kit_db::{At, Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{InvoiceId, MovementId, PartyId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::access::names_of;
use crate::billing::{json_of, number_of};
use crate::invoices::{head, refused};
use crate::module::{About, whom};
use crate::module::{accept, acting, said, tell};
use crate::once::Once;
use crate::queries::{
    MatchPaymentRow, NoticesDone, NoticesOpen, PaymentBook, PaymentReturn, RemindersTake,
};
use crate::{
    BusinessEvent, BusinessInvoicePaid, BusinessModule, Fault, Incoming, MatchPaymentRequest,
    MatchPaymentResponse, Notice, op,
};

/// What a payment left of an item.
struct Paid {
    invoice: Option<InvoiceId>,
    collection: Option<UuidText>,
    amount: Money,
    open: i64,
    movement: MovementId,
}

async fn tell_paid(tx: &mut Tx<'_>, account: &str, paid: Paid) -> Result<(), Fault> {
    let about = match (&paid.invoice, &paid.collection) {
        (Some(invoice), _) => (Some(invoice.to_string()), None),
        (None, collection) => (None, collection.as_ref().map(ToString::to_string)),
    };
    let about = match (&about.0, &about.1) {
        (Some(invoice), _) => About::Invoice(invoice),
        (None, Some(collection)) => About::Collection(collection),
        (None, None) => About::Company,
    };
    let event = BusinessInvoicePaid {
        party_ids: whom(tx, account, about).await?,
        invoice_id: paid.invoice,
        collection_id: paid.collection,
        amount: paid.amount,
        open_amount: Money::new(paid.amount.currency(), paid.open),
        movement_id: paid.movement,
    };
    tell(tx, account, BusinessEvent::InvoicePaid(event)).await
}

/// Counts a payment once and tells what it paid.
async fn book(tx: &mut Tx<'_>, movement: MovementId, money: &Incoming) -> Result<(), Fault> {
    let (id, wallet) = (movement.to_string(), money.wallet.to_string());
    let amount = money.amount;
    let currency = amount.currency().code();
    let reference = money.reference.as_deref();
    let at = At(money.received_at);
    let params = (
        &*id,
        &*wallet,
        amount.minor_units(),
        currency,
        reference,
        at,
    );
    let row = tx.optional::<PaymentBook>(params).await?;
    let told = json_of(&row.ok_or(Fault::Damaged("answer"))?.0)?;
    tell_matched(tx, &told, amount, movement).await
}

/// Tells what a booking paid, where it paid something.
pub(crate) async fn tell_matched(
    tx: &mut Tx<'_>,
    told: &Value,
    amount: Money,
    movement: MovementId,
) -> Result<(), Fault> {
    if said(told, "outcome") != "MATCHED" {
        return Ok(());
    }
    let invoice = told.get("invoice").and_then(Value::as_str);
    let collection = told.get("collection").and_then(Value::as_str);
    let damaged = || Fault::Damaged("item");
    let paid = Paid {
        invoice: invoice
            .map(InvoiceId::parse)
            .transpose()
            .map_err(|_| damaged())?,
        collection: collection
            .map(UuidText::parse)
            .transpose()
            .map_err(|_| damaged())?,
        amount,
        open: number_of(told, "open")?,
        movement,
    };
    tell_paid(tx, said(told, "account"), paid).await
}

impl BusinessModule {
    /// The engine reports that a movement came in, or was returned or reversed. What it says of
    /// the movement is asked of it, never taken from the report. Each counts once.
    ///
    /// # Errors
    /// The engine did not answer, or the database did not do the work.
    pub async fn payment_changed(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.PaymentChanged",
            "ask",
            Moment::BeforeSending,
        ));
        let money = self.billing.payment(movement).await?;
        if money.amount.minor_units() <= 0 {
            return Ok(());
        }
        self.boundaries.step_boundary(Boundary::new(
            "business.PaymentChanged",
            "book",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.PaymentChanged"), |tx| {
            let money = &money;
            Box::pin(async move {
                let Some(reason) = money.returned.as_deref() else {
                    return book(tx, movement, money).await;
                };
                let id = movement.to_string();
                tx.optional::<PaymentReturn>((&id, reason)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn do_match_payment(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::MatchPayment>,
        request: MatchPaymentRequest,
    ) -> Result<MatchPaymentResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::MatchPayment>();
        let (member, wallets) = self.writer(tx, who, &names).await?;
        let invoice = request.invoice_id.to_string();
        let found = head(tx, &member.account, &wallets, &invoice).await?;
        self.touching(tx, who, &names, &found.wallet, found.gross)
            .await?;
        let (movement, actor) = (request.movement_id.to_string(), who.actor());
        let scope: Vec<&str> = wallets.iter().map(String::as_str).collect();
        let params = (&*member.account, &*movement, &*invoice, &*scope, &*actor);
        let row = tx.optional::<MatchPaymentRow>(params).await?;
        let told = json_of(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        refused(said(&told, "outcome"))?;
        let currency: Currency = found.gross.currency();
        let paid = Paid {
            invoice: Some(request.invoice_id),
            collection: None,
            amount: Money::new(currency, number_of(&told, "amount")?),
            open: number_of(&told, "open")?,
            movement: request.movement_id,
        };
        tell_paid(tx, &member.account, paid).await?;
        let answer: MatchPaymentResponse = accept(json!({ "invoice": told.get("invoice") }))?;
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.MatchPayment",
            "match_payment",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    /// The job that marks what is overdue, writes today's reminders and sends what waits for
    /// its payer. A notice that could not be sent is tried again.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn remind_due(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let plan = &self.settings.reminder_plan.days();
        self.boundaries.step_boundary(Boundary::new(
            "business.RemindDue",
            "take",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.RemindDue"), |tx| {
            Box::pin(async move {
                tx.optional::<RemindersTake>((plan,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let open = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<NoticesOpen>(()).await }))
            .await?;
        let mut sent = Vec::new();
        for (id, kind, organisation, payer, item, line, reference, units, currency) in open {
            let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
            PartyId::parse(&organisation).map_err(|_| Fault::Damaged("party"))?;
            let notice = Notice {
                id,
                kind,
                organisation,
                payer,
                item,
                line,
                reference,
                open: Money::new(currency, units),
            };
            self.boundaries.step_boundary(Boundary::new(
                "business.RemindDue",
                "notify",
                Moment::BeforeSending,
            ));
            if self.billing.notify(&notice).await.is_ok() {
                sent.push(notice.id);
            }
        }
        let count = sent.len();
        self.boundaries.step_boundary(Boundary::new(
            "business.RemindDue",
            "done",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.RemindDue"), |tx| {
            let sent = &sent;
            Box::pin(async move {
                let ids: Vec<&str> = sent.iter().map(String::as_str).collect();
                tx.optional::<NoticesDone>((&ids,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(count)
    }
}
