// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Invoices: drafts, lists and the link (BUS-070, BUS-072, BUS-075, BUS-076).

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{InvoiceId, PartyId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::access::{Acting, names_of};
use crate::billing::{json_of, link_hash, number_of, totals};
use crate::module::{accept, acting, one_row, read_answer, said};
use crate::once::Once;
use crate::queries::{
    ChangeInvoiceRow, CreateInvoiceRow, InvoiceGet, InvoiceHead, InvoiceList, OpenInvoiceRow,
    UnmatchedList,
};
use crate::{
    BusinessError, BusinessInvoiceLine, BusinessInvoiceState, BusinessModule, ChangeInvoiceRequest,
    ChangeInvoiceResponse, CreateInvoiceRequest, CreateInvoiceResponse, Fault, GetInvoiceRequest,
    GetInvoiceResponse, ListInvoicesRequest, ListInvoicesResponse, ListUnmatchedRequest,
    ListUnmatchedResponse, OpenInvoiceRequest, OpenInvoiceResponse, op,
};

/// An invoice of the company within the accounts that the right covers.
pub(crate) struct Head {
    pub(crate) wallet: String,
    pub(crate) gross: Money,
    pub(crate) registration: String,
    pub(crate) invoice: Value,
    /// What the authority gave, where it has.
    pub(crate) authority: Value,
}

/// One outside them is answered like one that does not exist.
pub(crate) async fn head(
    tx: &mut Tx<'_>,
    account: &str,
    wallets: &[String],
    id: &str,
) -> Result<Head, Fault> {
    let wallets: Vec<&str> = wallets.iter().map(String::as_str).collect();
    let row = tx.optional::<InvoiceHead>((account, &wallets, id)).await?;
    let value = json_of(&row.ok_or(Fault::not_found())?.0)?;
    let currency = Currency::parse(said(&value, "currency"));
    let currency = currency.map_err(|_| Fault::Damaged("currency"))?;
    Ok(Head {
        wallet: said(&value, "wallet").to_owned(),
        gross: Money::new(currency, number_of(&value, "gross")?),
        registration: said(&value, "registration").to_owned(),
        invoice: value.get("invoice").cloned().unwrap_or_default(),
        authority: value.get("authority").cloned().unwrap_or_default(),
    })
}

/// What a draft holds, checked and summed.
struct Draft<'a> {
    lines: &'a [BusinessInvoiceLine],
    customer: String,
    due: String,
    currency: Currency,
}

impl Draft<'_> {
    fn payload(&self) -> Result<(Value, Money), Fault> {
        let (net, tax, gross) = totals(self.currency, self.lines)?;
        let lines: Vec<Value> = self.lines.iter().map(Wire::write).collect();
        let body = json!({ "lines": lines, "customer": self.customer, "due": self.due,
            "currency": self.currency.code(), "net": net, "tax": tax, "gross": gross });
        Ok((body, Money::new(self.currency, gross)))
    }
}

/// The customer and the private texts of a request.
fn references(customer: Option<&str>, lines: &[BusinessInvoiceLine]) -> Vec<String> {
    let texts = lines.iter().map(|line| line.description_ref.to_string());
    customer
        .map(str::to_owned)
        .into_iter()
        .chain(texts)
        .collect()
}

impl BusinessModule {
    pub(crate) async fn owned(
        &self,
        organisation: PartyId,
        references: &[String],
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.References",
            "check",
            Moment::BeforeSending,
        ));
        if self.billing.owns(organisation, references).await? {
            Ok(())
        } else {
            Err(Fault::not_found())
        }
    }

    pub(crate) async fn currency_of(&self, wallet: &str) -> Result<Currency, Fault> {
        let wallet = kit_ids::WalletId::parse(wallet).map_err(|_| Fault::Damaged("wallet"))?;
        self.boundaries.step_boundary(Boundary::new(
            "business.Currency",
            "check",
            Moment::BeforeSending,
        ));
        Ok(self.billing.currency_of(wallet).await?)
    }

    pub(crate) async fn do_create_invoice(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CreateInvoice>,
        request: CreateInvoiceRequest,
    ) -> Result<CreateInvoiceResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::CreateInvoice>();
        let (member, wallets) = self.writer(tx, who, &names).await?;
        // The invoice belongs to the first account that the right covers.
        let wallet = wallets.first().ok_or(Fault::not_allowed())?;
        let customer = request.customer_ref.to_string();
        let owned = references(Some(&customer), &request.lines);
        self.owned(who.organisation, &owned).await?;
        let draft = Draft {
            lines: &request.lines,
            customer,
            due: request.due_date.to_string(),
            currency: self.currency_of(wallet).await?,
        };
        let (mut body, gross) = draft.payload()?;
        self.touching(tx, who, &names, wallet, gross).await?;
        let series = request
            .series
            .as_ref()
            .map_or("main", kit_contract::Code::as_str);
        let plan = request
            .reminder_plan
            .as_ref()
            .map(kit_contract::Code::as_str);
        if let Some(object) = body.as_object_mut() {
            object.insert("series".to_owned(), json!(series));
            object.insert("plan".to_owned(), json!(plan));
        }
        let id = InvoiceId::new(&*self.clock, &*self.random).to_string();
        let body = body.to_string();
        let (actor, account) = (who.person.to_string(), &member.account);
        let params = (&*id, &**account, &**wallet, &*body, &*actor);
        let made = tx.optional::<CreateInvoiceRow>(params).await?;
        let made = json_of(&made.ok_or(Fault::Damaged("answer"))?.0)?;
        let answer: CreateInvoiceResponse = accept(json!({ "invoice": made }))?;
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.CreateInvoice",
            "create_invoice",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_change_invoice(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ChangeInvoice>,
        request: ChangeInvoiceRequest,
    ) -> Result<ChangeInvoiceResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::ChangeInvoice>();
        let (member, wallets) = self.writer(tx, who, &names).await?;
        let id = request.invoice_id.to_string();
        let old = head(tx, &member.account, &wallets, &id).await?;
        self.touching(tx, who, &names, &old.wallet, old.gross)
            .await?;
        let kept = |key: &str| said(&old.invoice, key).to_owned();
        let customer = request.customer_ref.as_ref().map(ToString::to_string);
        let owned = references(customer.as_deref(), &request.lines);
        self.owned(who.organisation, &owned).await?;
        let draft = Draft {
            lines: &request.lines,
            customer: customer.unwrap_or_else(|| kept("customerRef")),
            due: request
                .due_date
                .map_or_else(|| kept("dueDate"), |d| d.to_string()),
            currency: old.gross.currency(),
        };
        let (body, gross) = draft.payload()?;
        self.touching(tx, who, &names, &old.wallet, gross).await?;
        let (body, actor) = (body.to_string(), who.person.to_string());
        let params = (&*member.account, &*id, &*body, &*actor);
        let row = tx.optional::<ChangeInvoiceRow>(params).await?;
        let told = json_of(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        refused(said(&told, "outcome"))?;
        let answer: ChangeInvoiceResponse = accept(json!({ "invoice": told.get("invoice") }))?;
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.ChangeInvoice",
            "change_invoice",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_get_invoice(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetInvoice>,
        request: GetInvoiceRequest,
    ) -> Result<GetInvoiceResponse, Fault> {
        let (member, wallets) = self.reader(ctx, admitted).await?;
        let id = request.invoice_id.to_string();
        let rows = ctx
            .read_boxed(|rx| {
                let (account, wallets, id) = (&member.account, &wallets, &id);
                Box::pin(async move {
                    let wallets: Vec<&str> = wallets.iter().map(String::as_str).collect();
                    rx.all::<InvoiceGet>((account, &wallets, id)).await
                })
            })
            .await?;
        read_answer(&one_row(rows).ok_or(Fault::not_found())?)
    }

    pub(crate) async fn do_list_invoices(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListInvoices>,
        request: ListInvoicesRequest,
    ) -> Result<ListInvoicesResponse, Fault> {
        let (member, wallets) = self.reader(ctx, admitted).await?;
        let state = request.state.map(BusinessInvoiceState::code);
        let after = request.page_token.map(|t| t.as_str().to_owned());
        let rows = ctx
            .read_boxed(|rx| {
                let (account, wallets) = (&member.account, &wallets);
                let after = after.as_deref();
                Box::pin(async move {
                    let wallets: Vec<&str> = wallets.iter().map(String::as_str).collect();
                    rx.all::<InvoiceList>((account, &wallets, state, after))
                        .await
                })
            })
            .await?;
        read_answer(&one_row(rows).ok_or(Fault::Damaged("answer"))?)
    }

    pub(crate) async fn do_list_unmatched(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListUnmatched>,
        request: ListUnmatchedRequest,
    ) -> Result<ListUnmatchedResponse, Fault> {
        let (member, wallets) = self.reader(ctx, admitted).await?;
        let after = request.page_token.map(|t| t.as_str().to_owned());
        let rows = ctx
            .read_boxed(|rx| {
                let (account, wallets) = (&member.account, &wallets);
                let after = after.as_deref();
                Box::pin(async move {
                    let wallets: Vec<&str> = wallets.iter().map(String::as_str).collect();
                    rx.all::<UnmatchedList>((account, &wallets, after)).await
                })
            })
            .await?;
        read_answer(&one_row(rows).ok_or(Fault::Damaged("answer"))?)
    }

    /// One query for every token, known or not; only its hash leaves this program.
    pub(crate) async fn do_open_invoice(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::OpenInvoice>,
        request: OpenInvoiceRequest,
    ) -> Result<OpenInvoiceResponse, Fault> {
        let hash = link_hash(self.keys()?, request.link_token.as_str());
        self.boundaries.step_boundary(Boundary::new(
            "business.OpenInvoice",
            "open",
            Moment::BeforeChange,
        ));
        let cause = Cause::operation(op::OpenInvoice::OPERATION.full_name);
        let row = ctx
            .transaction_boxed(cause, |tx| {
                let hash = &hash;
                Box::pin(async move {
                    let row = tx.optional::<OpenInvoiceRow>((hash,)).await?;
                    Ok::<_, Fault>(row.and_then(|row| row.0))
                })
            })
            .await?;
        read_answer(&row.ok_or(Fault::not_found())?)
    }
}

/// What the database said instead of doing it.
pub(crate) fn refused(outcome: &str) -> Result<(), Fault> {
    match outcome {
        "OK" => Ok(()),
        "NOT_FOUND" => Err(Fault::not_found()),
        "LOCKED" => Err(BusinessError::InvoiceLocked.into()),
        "TOO_HIGH" => Err(BusinessError::CreditTooHigh.into()),
        "PAID" => Err(BusinessError::PayerHasPaid.into()),
        "TAKEN" | "STATE" => Err(Fault::changed()),
        "CURRENCY" => Err(Fault::invalid("movement_id")),
        "TWICE" => Err(Fault::invalid("payers")),
        _ => Err(Fault::Damaged("outcome")),
    }
}

impl Acting {
    pub(crate) fn actor(self) -> String {
        self.person.to_string()
    }
}
