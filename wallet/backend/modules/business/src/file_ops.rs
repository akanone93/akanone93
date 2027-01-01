// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Check and submission of payment files (BUS-031 to BUS-039).

use kit_contract::{Admitted, Halt, UuidText};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_money::Money;
use serde_json::{Value, json};

use crate::access::{Acting, Member, Touches, member_in};
use crate::file_csv::{self, Sheet};
use crate::file_head::{Head, closed, container, head, marked};
use crate::file_upload::joined;
use crate::file_xml;
use crate::module::{About, whom};
use crate::module::{accept, acting, tell};
use crate::once::Once;
use crate::orders::NewOrder;
use crate::queries::{
    DebitContent, FileSource, PriceFile, PutDebitLines, PutLines, RejectFile, SubmitTheFile,
};
use crate::{
    BusinessBulkChecked, BusinessError, BusinessEvent, BusinessFileState, BusinessModule,
    BusinessOrderKind, CheckFileRequest, CheckFileResponse, Container, Fault, Price, Scanned,
    SubmitFileRequest, SubmitFileResponse, op,
};

impl BusinessModule {
    /// The right of the person on the account and amount of a file of this company.
    pub(crate) async fn may_file(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        file: &str,
        amount: Option<i64>,
    ) -> Result<(Member, Head), Fault> {
        self.may_file_as(tx, who, file, amount, &["create"]).await
    }

    /// The same for one of these actions on the service of the file.
    pub(crate) async fn may_file_as(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        file: &str,
        amount: Option<i64>,
        actions: &[&str],
    ) -> Result<(Member, Head), Fault> {
        let member = member_in(tx, who, true).await?;
        let found = head(tx, file, Some(&member.account)).await?;
        let amount = amount.unwrap_or_else(|| found.number("largest"));
        let amount = found
            .money("total")
            .ok()
            .map(|total| Money::new(total.currency(), amount));
        let touches = Touches {
            wallet: Some(found.word("wallet")),
            amount,
        };
        let names: Vec<String> = actions
            .iter()
            .map(|action| format!("company.{}.{action}", found.service()))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        self.require_in(tx, who, &names, touches).await?;
        Ok((member, found))
    }

    pub(crate) async fn do_check_file(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CheckFile>,
        request: CheckFileRequest,
    ) -> Result<CheckFileResponse, Halt<BusinessError>> {
        let record = request.file_id.to_string();
        self.check(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn check(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CheckFile>,
        request: CheckFileRequest,
    ) -> Result<CheckFileResponse, Fault> {
        let flow = "business.CheckFile";
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        let file = request.file_id.to_string();
        let keys = self.files_joined()?;
        self.boundaries
            .step_boundary(Boundary::new(flow, "scan", Moment::BeforeChange));
        let (answered, upload) = ctx
            .transaction_boxed(Cause::operation(flow), |tx| {
                let (once, file) = (&once, &file);
                Box::pin(async move {
                    if let Some(answer) = once.first::<CheckFileResponse>(tx).await? {
                        return Ok((Some(answer), None));
                    }
                    let (_, found) = self.may_file(tx, who, file, None).await?;
                    match found.word("state") {
                        "checked" => Ok((None, None)),
                        "uploaded" if !found.word("copy_of").is_empty() => {
                            Ok((None, Some((Vec::new(), found))))
                        }
                        "uploaded" => {
                            let row = tx.optional::<FileSource>((file,)).await?;
                            let (caller, key) = row.ok_or(Fault::Damaged("upload"))?;
                            let bytes = joined(tx, keys, &caller, &key).await?;
                            Ok::<_, Fault>((None, Some((bytes, found))))
                        }
                        _ => Err(closed(&found)),
                    }
                })
            })
            .await?;
        if let Some(answer) = answered {
            return Ok(answer);
        }
        if let Some((bytes, found)) = upload {
            if found.word("copy_of").is_empty() {
                self.read_in(ctx, who, &file, &bytes, &found).await?;
            } else {
                self.copy_in(ctx, who, &file, &found).await?;
            }
        }
        self.price_checked(ctx, who, &once, &file).await
    }

    /// The virus check, the reader and the vault; then the lines are written once.
    async fn read_in(
        &self,
        ctx: &mut Context,
        who: Acting,
        file: &str,
        bytes: &[u8],
        found: &Head,
    ) -> Result<(), Fault> {
        let flow = "business.CheckFile";
        self.boundaries
            .step_boundary(Boundary::new(flow, "scan", Moment::BeforeSending));
        let charge = found.word("kind") == "collections";
        // Asked before the lines go anywhere: debits that are off take nothing in.
        let terms = if charge {
            Some(self.debit_terms(found.organisation()?).await?)
        } else {
            None
        };
        let scanned = self.file_work.scan(bytes).await?;
        let mut named = Vec::new();
        let sheet = match scanned {
            Scanned::Infected => {
                let refusal = BusinessError::FileUnsafe;
                return self.reject(ctx, file, "WLT-2161", &[], refusal).await;
            }
            Scanned::Clean => match self.read_sheet(bytes, found, &mut named) {
                Ok(sheet) => sheet,
                Err(rows) => {
                    let numbers = rows.iter().filter_map(|r| i32::try_from(*r).ok());
                    let numbers: Vec<i32> = numbers.collect();
                    let refusal = BusinessError::FileUnreadable { rows };
                    return self.reject(ctx, file, "WLT-2162", &numbers, refusal).await;
                }
            },
        };
        self.boundaries
            .step_boundary(Boundary::new(flow, "check_lines", Moment::BeforeSending));
        let organisation = found.organisation()?;
        let payees = self
            .file_work
            .take_lines(organisation, found.wallet()?, &sheet.lines)
            .await?;
        let mut lines = marked(&sheet, &payees);
        crate::debit_csv::name(&mut lines, &named);
        let lines = Value::Array(lines).to_string();
        let days = i32::try_from(self.settings.files.similar_days).unwrap_or(i32::MAX);
        self.boundaries
            .step_boundary(Boundary::new(flow, "check_lines", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(flow), |tx| {
            let (lines, currency) = (&lines, sheet.currency);
            Box::pin(async move {
                self.may_file(tx, who, file, Some(sheet.largest))
                    .await
                    .map(drop)?;
                if let Some(terms) = terms {
                    let life = i32::from(terms.mandate_days);
                    let params = (file, &**lines, currency.code(), days, life);
                    tx.optional::<PutDebitLines>(params).await?;
                } else {
                    let params = (file, &**lines, currency.code(), days);
                    tx.optional::<PutLines>(params).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The sheet of a file; of a charge also what each line names of its mandate.
    fn read_sheet(
        &self,
        bytes: &[u8],
        found: &Head,
        named: &mut Vec<crate::debit_csv::Named>,
    ) -> Result<Sheet, Vec<u32>> {
        if found.word("kind") != "collections" {
            return self.sheet_of(bytes, found);
        }
        let (sheet, read) = crate::debit_csv::read(bytes)?;
        *named = read;
        Ok(sheet)
    }

    /// The lines as the format of the upload says them.
    fn sheet_of(&self, bytes: &[u8], found: &Head) -> Result<Sheet, Vec<u32>> {
        let format = found.word("format");
        if format != "pain001" {
            return file_csv::read(bytes, format == "spreadsheet_csv");
        }
        let read = file_xml::read(bytes)?;
        // A file that asks for a later day than the upload is not paid before it.
        let today = self.today();
        let day = found.0.get("execute_on").and_then(Value::as_str);
        let day = day.unwrap_or(&today);
        let later = read.wanted.is_some_and(|wanted| *wanted > *day);
        if later || read.sheet.lines.len() > self.settings.files.max_lines {
            return Err(vec![1]);
        }
        Ok(read.sheet)
    }

    async fn reject(
        &self,
        ctx: &mut Context,
        file: &str,
        reason: &str,
        rows: &[i32],
        refusal: BusinessError,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.CheckFile",
            "scan",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.CheckFile"), |tx| {
            Box::pin(async move {
                tx.optional::<RejectFile>((file, reason, rows)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Err(refusal.into())
    }

    /// Fee total and content of the lines that are paid (BUS-039), then the answer.
    async fn price_checked(
        &self,
        ctx: &mut Context,
        who: Acting,
        once: &Once,
        file: &str,
    ) -> Result<CheckFileResponse, Fault> {
        let flow = "business.CheckFile";
        self.boundaries
            .step_boundary(Boundary::new(flow, "check_lines", Moment::BeforeChange));
        let (found, items) = ctx
            .transaction_boxed(Cause::operation(flow), |tx| {
                Box::pin(async move {
                    let (_, found) = self.may_file(tx, who, file, None).await?;
                    if found.number("faulty") > 0 || found.number("number") == 0 {
                        return Ok((found, None));
                    }
                    let items = container(tx, file, &found).await?;
                    Ok::<_, Fault>((found, Some(items)))
                })
            })
            .await?;
        let price = match &items {
            Some(items) => {
                self.boundaries.step_boundary(Boundary::new(
                    flow,
                    "check_lines",
                    Moment::BeforeSending,
                ));
                let price = self.price_of(ctx, &found, items).await?;
                if price.fee_total.currency() != items.total.currency() {
                    return Err(Fault::unavailable());
                }
                Some((price, items.total.minor_units()))
            }
            None => None,
        };
        self.boundaries
            .step_boundary(Boundary::new(flow, "check_lines", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(flow), |tx| {
            let price = &price;
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                let (member, _) = self.may_file(tx, who, file, None).await?;
                if let Some((price, total)) = price {
                    let fee = price.fee_total.minor_units();
                    let params = (file, *total, &*price.content_hash, fee);
                    if !tx
                        .optional::<PriceFile>(params)
                        .await?
                        .is_some_and(|row| row.0)
                    {
                        return Err(Fault::changed());
                    }
                }
                let found = head(tx, file, Some(&member.account)).await?;
                let answer = CheckFileResponse {
                    file: accept(found.0.get("file").cloned().unwrap_or_default())?,
                };
                let count = |key| u32::try_from(found.number(key)).unwrap_or_default();
                let event = BusinessBulkChecked {
                    party_ids: whom(tx, &member.account, About::File(file)).await?,
                    file_id: accept(json!(file))?,
                    good_count: count("good"),
                    warning_count: count("warnings"),
                    faulty_count: count("faulty"),
                };
                tell(tx, &member.account, BusinessEvent::BulkChecked(event)).await?;
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    /// Fee and content. The content of a charge is made by the database, over every line with
    /// its mandate; only its fee is asked.
    async fn price_of(
        &self,
        ctx: &mut Context,
        found: &Head,
        items: &Container,
    ) -> Result<Price, Fault> {
        let organisation = found.organisation()?;
        if found.word("kind") != "collections" {
            return Ok(self.file_work.price(organisation, items).await?);
        }
        let fee_total = self.debits.fee(organisation, items).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.CheckFile",
            "check_lines",
            Moment::BeforeChange,
        ));
        let file = items.file_id.as_str();
        let row = ctx
            .transaction_boxed(Cause::operation("business.CheckFile"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<DebitContent>((file,)).await?) })
            })
            .await?;
        let content_hash = row.ok_or(Fault::Damaged("content"))?.0;
        Ok(Price {
            content_hash,
            fee_total,
        })
    }

    /// A charge is sent for approval only while the debits are on (BUS-084).
    async fn still_on(&self, ctx: &mut Context, who: Acting, file: &str) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.SubmitFile",
            "create_order",
            Moment::BeforeChange,
        ));
        let found = ctx
            .transaction_boxed(Cause::operation("business.SubmitFile"), |tx| {
                Box::pin(async move { head(tx, file, None).await })
            })
            .await?;
        if found.word("kind") == "collections" && found.organisation()? == who.organisation {
            self.boundaries.step_boundary(Boundary::new(
                "business.SubmitFile",
                "create_order",
                Moment::BeforeSending,
            ));
            self.debit_terms(who.organisation).await?;
        }
        Ok(())
    }

    pub(crate) async fn do_submit_file(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitFile>,
        request: SubmitFileRequest,
    ) -> Result<SubmitFileResponse, Halt<BusinessError>> {
        let record = request.file_id.to_string();
        self.submit(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn submit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitFile>,
        request: SubmitFileRequest,
    ) -> Result<SubmitFileResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        self.still_on(ctx, who, &request.file_id.to_string())
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.SubmitFile",
            "create_order",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("business.SubmitFile"), |tx| {
                let (once, request) = (&once, &request);
                Box::pin(async move { self.submit_in(tx, admitted, who, once, request).await })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.SubmitFile",
            "create_order",
            Moment::AfterChange,
        ));
        Ok(answer)
    }

    async fn submit_in(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SubmitFile>,
        who: Acting,
        once: &Once,
        request: &SubmitFileRequest,
    ) -> Result<SubmitFileResponse, Fault> {
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let file = request.file_id.to_string();
        let (member, found) = self.may_file(tx, who, &file, None).await?;
        // The creator of the file sends it, so that nobody approves an own file as a second.
        if found.word("creator") != who.person.to_string() {
            return Err(BusinessError::RightMissing.into());
        }
        let approved = admitted.evidence().approval();
        let approved = approved.filter(|a| a.act().as_str() == "payment_file");
        let approved = approved.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        let hash = approved.content().as_str();
        let reason = request
            .duplicate_reason_ref
            .as_ref()
            .map(ToString::to_string);
        let params = (&*member.account, &*file, hash, reason.as_deref());
        let done = tx.optional::<SubmitTheFile>(params).await?;
        match done.as_ref().map(|d| d.0.as_str()) {
            Some("OK") => {}
            Some("NOT_OPEN") => return Err(BusinessError::OrderNotOpen.into()),
            Some("FAULTY") => return Err(BusinessError::FaultyLines.into()),
            Some("CONTENT_CHANGED") => return Err(BusinessError::ContentChanged.into()),
            Some("DUPLICATE") => return Err(BusinessError::FileAlreadySent.into()),
            _ => return Err(Fault::not_found()),
        }
        let order = NewOrder {
            account: &member.account,
            creator: who.person,
            kind: BusinessOrderKind::File,
            service: found.service(),
            content_id: &file,
            wallet: found.word("wallet"),
            amount: found.money("total")?,
            movement_type: None,
            new_supplier: false,
            supplier: None,
            content_hash: hash,
            urgent: false,
            execute_on: found.0.get("execute_on").and_then(Value::as_str),
            deadline: None,
        };
        let sent = self.create_order(tx, &order).await?;
        let answer = SubmitFileResponse {
            order_id: UuidText::parse(&sent.id).map_err(|_| Fault::Damaged("order"))?,
            state: BusinessFileState::Submitted,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }
}
