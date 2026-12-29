// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What leaves or ends an invoice: sending, cancelling, credit notes and the registration with
//! the authority (BUS-070, BUS-071, BUS-072, BUS-086).

use kit_contract::{Admitted, Halt};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::access::{Acting, names_of};
use crate::billing::{json_of, link_of};
use crate::invoices::{Head, head, refused};
use crate::module::{accept, acting, said};
use crate::once::Once;
use crate::queries::{CreditInvoiceRow, RegistrationDone, RegistrationDue, SendInvoiceRow};
use crate::{
    BusinessError, BusinessInvoiceState, BusinessModule, CancelInvoiceRequest,
    CancelInvoiceResponse, CreateCreditNoteRequest, CreateCreditNoteResponse, Fault,
    SendInvoiceRequest, SendInvoiceResponse, TaxRule, op,
};

/// What the first transaction of sending leaves for the steps outside.
struct Numbered {
    invoice: Value,
    registration: String,
    authority: Value,
}

/// The value that the tax rule gives a new document.
fn registration_of(rule: TaxRule) -> &'static str {
    match rule {
        TaxRule::NotRequired => "none",
        TaxRule::Before => "waiting",
        TaxRule::Later => "late",
    }
}

impl BusinessModule {
    /// An unknown rule is never "none is needed".
    async fn tax_rule(
        &self,
        who: Acting,
        operation: &'static str,
        kind: &'static str,
    ) -> Result<TaxRule, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(operation, "tax_rule", Moment::BeforeSending));
        Ok(self.billing.tax_rule(who.organisation, kind).await?)
    }

    /// Registers one document and records what the authority gave.
    async fn register_one(
        &self,
        ctx: &mut Context,
        who: Acting,
        invoice: &str,
        credit: Option<i64>,
        content: &str,
    ) -> Result<Value, Fault> {
        let id = credit.map_or_else(|| invoice.to_owned(), |n| format!("{invoice}/credit/{n}"));
        self.boundaries.step_boundary(Boundary::new(
            "business.Register",
            "register",
            Moment::BeforeSending,
        ));
        let given = self
            .billing
            .register(who.organisation, &id, content)
            .await?;
        let authority = json!({ "number": given.number, "signature": given.signature,
            "code": given.code });
        let done = json!([{ "invoice": invoice, "credit": credit, "authority": authority }]);
        self.record_registered(ctx, done.to_string()).await?;
        Ok(authority)
    }

    async fn record_registered(&self, ctx: &mut Context, done: String) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.Register",
            "registered",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.Register"), |tx| {
            let done = &done;
            Box::pin(async move {
                tx.optional::<RegistrationDone>((done,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The job of the part `worker` that registers what still has to be (`BUS-086`). What the
    /// authority does not take stays for the next run; it is registered once.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn register_due(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let due = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<RegistrationDue>(()).await }))
            .await?;
        let mut given = Vec::new();
        for (invoice, credit, _, organisation, content) in due {
            let organisation = kit_ids::PartyId::parse(&organisation);
            let organisation = organisation.map_err(|_| Fault::Damaged("party"))?;
            let id = credit.map_or_else(|| invoice.clone(), |n| format!("{invoice}/credit/{n}"));
            self.boundaries.step_boundary(Boundary::new(
                "business.RegisterDue",
                "register",
                Moment::BeforeSending,
            ));
            if let Ok(a) = self.billing.register(organisation, &id, &content).await {
                given.push(json!({ "invoice": invoice, "credit": credit, "authority": {
                    "number": a.number, "signature": a.signature, "code": a.code } }));
            }
        }
        let count = given.len();
        if count > 0 {
            self.record_registered(ctx, Value::Array(given).to_string())
                .await?;
        }
        Ok(count)
    }

    pub(crate) async fn do_send_invoice(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SendInvoice>,
        request: SendInvoiceRequest,
    ) -> Result<SendInvoiceResponse, Halt<BusinessError>> {
        let record = request.invoice_id.to_string();
        self.deliver_invoice(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    /// Two steps: the number with the link in one transaction, then what happens outside.
    async fn deliver_invoice(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SendInvoice>,
        request: SendInvoiceRequest,
    ) -> Result<SendInvoiceResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        let scope = admitted.scope().ok_or(Fault::invalid("idempotency_key"))?;
        // The same key gives the same link, which is kept nowhere.
        let scope = format!("{} {} {}", scope.principal, scope.key, request.invoice_id);
        let (token, hash) = link_of(self.keys()?, &scope)?;
        let rule = self
            .tax_rule(who, "business.SendInvoice", "invoice")
            .await?;
        let id = request.invoice_id.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "business.SendInvoice",
            "number_invoice",
            Moment::BeforeChange,
        ));
        let numbered = ctx
            .transaction_boxed(Cause::operation("business.SendInvoice"), |tx| {
                let (once, id, hash) = (&once, &id, &hash);
                Box::pin(async move { self.number_in(tx, who, once, id, hash, rule).await })
            })
            .await?;
        let numbered = match numbered {
            Ok(mut answer) => {
                answer.link_token = Some(token);
                return Ok(answer);
            }
            Err(numbered) => numbered,
        };
        let mut content = numbered.invoice.clone();
        let mut authority = numbered.authority;
        if numbered.registration == "waiting" {
            authority = self
                .register_one(ctx, who, &id, None, &content.to_string())
                .await?;
        }
        // The document that is handed out carries what the authority gave (BUS-086).
        if let (false, Some(content)) = (authority.is_null(), content.as_object_mut()) {
            content.insert("authority".to_owned(), authority);
        }
        let content = content.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "business.SendInvoice",
            "send_invoice",
            Moment::BeforeSending,
        ));
        self.billing
            .hand_out(who.organisation, &content, request.by_message)
            .await?;
        let mut answer: SendInvoiceResponse = accept(json!({ "invoice": numbered.invoice }))?;
        self.boundaries.step_boundary(Boundary::new(
            "business.SendInvoice",
            "send_invoice",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.SendInvoice"), |tx| {
            let (once, answer) = (&once, &answer);
            Box::pin(async move {
                if once.first::<SendInvoiceResponse>(tx).await?.is_none() {
                    once.keep(tx, answer).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        answer.link_token = Some(token);
        Ok(answer)
    }

    /// The first answer of this key, or the invoice after it has its number and link.
    async fn number_in(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        once: &Once,
        id: &str,
        hash: &[u8],
        rule: TaxRule,
    ) -> Result<Result<SendInvoiceResponse, Numbered>, Fault> {
        if let Some(answer) = once.first(tx).await? {
            return Ok(Ok(answer));
        }
        let names = names_of::<op::SendInvoice>();
        let (member, wallets) = self.writer(tx, who, &names).await?;
        let found = head(tx, &member.account, &wallets, id).await?;
        self.touching(tx, who, &names, &found.wallet, found.gross)
            .await?;
        let reference = self.random_reference();
        let actor = who.actor();
        let registration = registration_of(rule);
        let params = (
            &*member.account,
            id,
            hash,
            &*reference,
            registration,
            &*actor,
        );
        let row = tx.optional::<SendInvoiceRow>(params).await?;
        let told = json_of(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        refused(said(&told, "outcome"))?;
        let Head {
            invoice,
            registration,
            authority,
            ..
        } = head(tx, &member.account, &wallets, id).await?;
        Ok(Err(Numbered {
            invoice,
            registration,
            authority,
        }))
    }

    pub(crate) async fn do_cancel_invoice(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelInvoice>,
        request: CancelInvoiceRequest,
    ) -> Result<CancelInvoiceResponse, Halt<BusinessError>> {
        let record = request.invoice_id.to_string();
        self.cancel_sent(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn cancel_sent(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelInvoice>,
        request: CancelInvoiceRequest,
    ) -> Result<CancelInvoiceResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        let rule = self
            .tax_rule(who, "business.CancelInvoice", "credit_note")
            .await?;
        let id = request.invoice_id.to_string();
        let reason = request.reason_ref.map(|r| r.to_string());
        if let Some(reason) = &reason {
            self.owned(who.organisation, core::slice::from_ref(reason))
                .await?;
        }
        let credit = Credit {
            id: &id,
            amount: None,
            reason: reason.as_deref(),
            registration: registration_of(rule),
        };
        self.boundaries.step_boundary(Boundary::new(
            "business.CancelInvoice",
            "cancel_invoice",
            Moment::BeforeChange,
        ));
        let (answer, made) = ctx
            .transaction_boxed(Cause::operation("business.CancelInvoice"), |tx| {
                let (once, credit) = (&once, &credit);
                Box::pin(async move {
                    if let Some(answer) = once.first::<CancelInvoiceResponse>(tx).await? {
                        return Ok((answer, None));
                    }
                    let names = names_of::<op::CancelInvoice>();
                    let made = self.credit_in(tx, who, &names, credit).await?;
                    let answer = CancelInvoiceResponse {
                        state: BusinessInvoiceState::Cancelled,
                    };
                    once.keep(tx, &answer).await?;
                    Ok::<_, Fault>((answer, made))
                })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.CancelInvoice",
            "register_credit",
            Moment::AfterChange,
        ));
        self.register_credit(ctx, who, &id, rule, made).await;
        Ok(answer)
    }

    /// The note stands whether the authority answers or not; the worker registers the rest.
    async fn register_credit(
        &self,
        ctx: &mut Context,
        who: Acting,
        invoice: &str,
        rule: TaxRule,
        made: Option<(i64, String)>,
    ) {
        if let Some((number, content)) = made.filter(|_| rule != TaxRule::NotRequired) {
            let done = self
                .register_one(ctx, who, invoice, Some(number), &content)
                .await;
            // Nothing is lost: the note stays `waiting` or `late`.
            drop(done);
        }
    }

    /// Writes the credit note, or cancels the draft, after rights, scope and ceiling.
    async fn credit_in(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        names: &[&str],
        credit: &Credit<'_>,
    ) -> Result<Option<(i64, String)>, Fault> {
        let (member, wallets) = self.writer(tx, who, names).await?;
        let found = head(tx, &member.account, &wallets, credit.id).await?;
        let value = credit.amount.unwrap_or(found.gross.minor_units());
        let value = kit_money::Money::new(found.gross.currency(), value);
        self.touching(tx, who, names, &found.wallet, value).await?;
        let actor = who.actor();
        let params = (
            &*member.account,
            credit.id,
            credit.amount,
            credit.reason,
            credit.registration,
            credit.amount.is_none(),
            &*actor,
        );
        let row = tx.optional::<CreditInvoiceRow>(params).await?;
        let told = json_of(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        refused(said(&told, "outcome"))?;
        let number = told.get("number").and_then(Value::as_i64);
        Ok(number.map(|number| (number, told.to_string())))
    }

    pub(crate) async fn do_create_credit_note(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateCreditNote>,
        request: CreateCreditNoteRequest,
    ) -> Result<CreateCreditNoteResponse, Halt<BusinessError>> {
        let record = request.invoice_id.to_string();
        self.credit(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn credit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateCreditNote>,
        request: CreateCreditNoteRequest,
    ) -> Result<CreateCreditNoteResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if request.amount.minor_units() <= 0 {
            return Err(Fault::invalid("amount"));
        }
        let rule = self
            .tax_rule(who, "business.CreateCreditNote", "credit_note")
            .await?;
        let id = request.invoice_id.to_string();
        let reason = request.reason_ref.map(|r| r.to_string());
        if let Some(reason) = &reason {
            self.owned(who.organisation, core::slice::from_ref(reason))
                .await?;
        }
        let credit = Credit {
            id: &id,
            amount: Some(request.amount.minor_units()),
            reason: reason.as_deref(),
            registration: registration_of(rule),
        };
        let amount = request.amount;
        self.boundaries.step_boundary(Boundary::new(
            "business.CreateCreditNote",
            "number_credit",
            Moment::BeforeChange,
        ));
        let (answer, made) = ctx
            .transaction_boxed(Cause::operation("business.CreateCreditNote"), |tx| {
                let (once, credit) = (&once, &credit);
                Box::pin(async move { self.note_in(tx, who, once, credit, amount).await })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.CreateCreditNote",
            "register_credit",
            Moment::AfterChange,
        ));
        self.register_credit(ctx, who, &id, rule, made).await;
        Ok(answer)
    }

    async fn note_in(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        once: &Once,
        credit: &Credit<'_>,
        amount: kit_money::Money,
    ) -> Result<(CreateCreditNoteResponse, Option<(i64, String)>), Fault> {
        if let Some(answer) = once.first(tx).await? {
            return Ok((answer, None));
        }
        let names = names_of::<op::CreateCreditNote>();
        let (member, wallets) = self.writer(tx, who, &names).await?;
        let found = head(tx, &member.account, &wallets, credit.id).await?;
        if found.gross.currency() != amount.currency() {
            return Err(Fault::invalid("amount"));
        }
        let made = self.credit_in(tx, who, &names, credit).await?;
        let number = made.as_ref().ok_or(Fault::Damaged("number"))?.0;
        let mut note = json!({ "number": number, "amount": kit_contract::Wire::write(&amount) });
        if let (Some(reason), Some(note)) = (credit.reason, note.as_object_mut()) {
            note.insert("reasonRef".to_owned(), json!(reason));
        }
        let answer: CreateCreditNoteResponse = accept(json!({ "creditNote": note }))?;
        once.keep(tx, &answer).await?;
        Ok((answer, made))
    }
}

/// A credit note to write; without an amount the whole open amount, which cancels.
struct Credit<'a> {
    id: &'a str,
    amount: Option<i64>,
    reason: Option<&'a str>,
    registration: &'static str,
}
