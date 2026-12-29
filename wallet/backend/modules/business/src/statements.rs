// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements, exports and their delivery (BUS-090, BUS-091).

use kit_contract::{Admitted, Approval};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, PartyId, WalletId};
use serde_json::{Value, json};

use crate::access::{Touches, names_of};
use crate::billing::hex;
use crate::formats::{Period, base64, camt053, csv, mt940};
use crate::forms;
use crate::module::{accept, acting, one_row, read_answer};
use crate::once::Once;
use crate::queries::{
    DeliveryDone, DeliveryList, DeliveryOpen, DeliveryPlan, ExportAsk, ExportFetched, ExportGet,
    ExportMade, ExportsAsked,
};
use crate::{
    BusinessError, BusinessExportFormat, BusinessModule, Fault, GetExportRequest,
    GetExportResponse, ListDeliveriesRequest, ListDeliveriesResponse, Parcel, RequestExportRequest,
    RequestExportResponse, SetDeliveryRequest, SetDeliveryResponse, Statement, op,
};

/// The largest part of a file in one answer.
const PART: usize = 700_000;

/// The statement adds up, and every booking lies in the period: otherwise no file is made.
fn consistent(statement: &Statement, from: CalendarDate, to: CalendarDate) -> bool {
    let inside = statement
        .entries
        .iter()
        .all(|e| from <= e.date && e.date <= to);
    let sum = statement
        .entries
        .iter()
        .try_fold(statement.opening, |sum, e| sum.checked_add(e.units));
    inside && sum == Some(statement.closing)
}

fn kind_of_media(format: &str) -> &'static str {
    match format {
        "camt053" => "application/xml",
        "csv" => "text/csv",
        "pdf" => "application/pdf",
        _ => "text/plain",
    }
}

impl BusinessModule {
    /// The file of one account and period in one format.
    async fn statement_file(
        &self,
        id: &str,
        wallet: &str,
        from: &str,
        to: &str,
        format: &str,
    ) -> Result<Vec<u8>, Fault> {
        let account = WalletId::parse(wallet).map_err(|_| Fault::Damaged("wallet"))?;
        let day = |text| CalendarDate::parse(text).map_err(|_| Fault::Damaged("date"));
        let (first, last) = (day(from)?, day(to)?);
        self.boundaries.step_boundary(Boundary::new(
            "business.Statement",
            "read_entries",
            Moment::BeforeSending,
        ));
        let statement = self.billing.statement(account, first, last).await?;
        if !consistent(&statement, first, last) {
            return Err(Fault::Damaged("statement"));
        }
        let period = Period {
            account: wallet,
            from,
            to,
        };
        Ok(match format {
            "csv" => csv(&period, &statement).into_bytes(),
            "camt053" => camt053(id, &period, &statement).into_bytes(),
            "mt940" => mt940(id, &period, &statement).into_bytes(),
            "pdf" => {
                self.boundaries.step_boundary(Boundary::new(
                    "business.Statement",
                    "render",
                    Moment::BeforeSending,
                ));
                let content = forms::statement(&period, &statement);
                let content = content.ok_or(Fault::Damaged("statement"))?;
                self.billing.pdf(&content.to_string()).await?
            }
            _ => return Err(Fault::Damaged("format")),
        })
    }

    pub(crate) async fn do_request_export(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RequestExport>,
        request: RequestExportRequest,
    ) -> Result<RequestExportResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::RequestExport>();
        let (member, wallets) = self.writer(tx, who, &names).await?;
        let wallet = request.wallet_id.to_string();
        if !wallets.contains(&wallet) {
            return Err(Fault::not_found());
        }
        let touches = Touches {
            wallet: Some(&wallet),
            amount: None,
        };
        self.require_in(tx, who, &names, touches).await?;
        let format = match request.format {
            BusinessExportFormat::Camt053 => "camt053",
            BusinessExportFormat::Mt940 => "mt940",
            BusinessExportFormat::Csv => "csv",
            BusinessExportFormat::Pdf => "pdf",
        };
        let (id, actor) = (self.new_uuid(), who.actor());
        let (from, to) = (request.from_date.to_string(), request.to_date.to_string());
        let params = (
            &*id,
            &*member.account,
            &*wallet,
            &*from,
            &*to,
            format,
            &*actor,
        );
        let said = tx.optional::<ExportAsk>(params).await?;
        // At most a year, and the first day before the last.
        if said.is_none_or(|row| row.0 != "DONE") {
            return Err(Fault::invalid("to_date"));
        }
        let answer: RequestExportResponse = accept(json!({ "exportId": id }))?;
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.RequestExport",
            "request_export",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    /// The job of the part `worker` that makes the files that were asked for. A file holds
    /// personal data: it is stored sealed.
    ///
    /// # Errors
    /// The database did not do the work, or there is no key.
    pub async fn make_exports(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let asked = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<ExportsAsked>(()).await }))
            .await?;
        let mut made = 0_usize;
        for (id, wallet, from, to, format) in asked {
            // What cannot be made now stays asked.
            let Ok(file) = self.statement_file(&id, &wallet, &from, &to, &format).await else {
                continue;
            };
            let digest = hex(aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &file).as_ref());
            let size = i64::try_from(file.len()).map_err(|_| Fault::Damaged("size"))?;
            let sealed = self.keys()?.seal(&id, &file);
            let sealed = sealed.ok_or(Fault::Damaged("seal"))?;
            self.boundaries.step_boundary(Boundary::new(
                "business.MakeExports",
                "keep_file",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("business.MakeExports"), |tx| {
                let (id, sealed, digest) = (&id, &sealed, &digest);
                Box::pin(async move {
                    tx.optional::<ExportMade>((id, sealed, digest, size))
                        .await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
            made = made.saturating_add(1);
        }
        Ok(made)
    }

    pub(crate) async fn do_get_export(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetExport>,
        request: GetExportRequest,
    ) -> Result<GetExportResponse, Fault> {
        let (member, wallets) = self.reader(ctx, admitted).await?;
        let id = request.export_id.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let (account, wallets, id) = (&member.account, &wallets, &id);
                Box::pin(async move {
                    let wallets: Vec<&str> = wallets.iter().map(String::as_str).collect();
                    rx.all::<ExportGet>((account, &wallets, id)).await
                })
            })
            .await?;
        let (_, sealed, digest, format) = row.into_iter().next().ok_or(Fault::not_found())?;
        let Some(sealed) = sealed else {
            return accept(json!({ "export": { "exportId": id, "ready": false } }));
        };
        let file = self.keys()?.open(&id, &sealed);
        let file = file.ok_or(Fault::Damaged("file"))?;
        let position = usize::try_from(request.position).unwrap_or(usize::MAX);
        let mut export = json!({ "exportId": id, "ready": true, "contentHash": digest });
        if let Some(chunk) = file.chunks(PART).nth(position) {
            let mut part = json!({ "position": request.position, "content": base64(chunk) });
            if request.position == 0 {
                let head = json!({ "kind": "statement", "mediaType": kind_of_media(&format),
                    "sizeBytes": file.len().to_string(), "sha256": digest });
                insert(&mut part, "head", head);
            }
            insert(&mut export, "part", part);
            self.record_fetch(ctx, &id, &acting(admitted)?.actor())
                .await?;
        }
        accept(json!({ "export": export }))
    }

    /// Each download is recorded per user (BUS-091).
    async fn record_fetch(&self, ctx: &mut Context, id: &str, actor: &str) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.GetExport",
            "record",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.GetExport"), |tx| {
            Box::pin(async move {
                tx.optional::<ExportFetched>((id, actor)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Asks for the target; it is in force when a second administrator agrees (BUS-015).
    pub(crate) async fn do_set_delivery(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetDelivery>,
        request: SetDeliveryRequest,
    ) -> Result<SetDeliveryResponse, Fault> {
        let who = acting(admitted)?;
        admitted
            .demand(&[Approval::ApprovePlus])
            .map_err(Fault::General)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::SetDelivery>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let target = request.target.code();
        let address = request.address_ref.as_str();
        self.boundaries.step_boundary(Boundary::new(
            "business.SetDelivery",
            "check_target",
            Moment::BeforeSending,
        ));
        let allowed = self
            .billing
            .target_allowed(who.organisation, target, address)
            .await?;
        if !allowed {
            return Err(Fault::invalid("address_ref"));
        }
        let format = request.format.code();
        let payload = json!({ "target": target, "address": address,
            "key": request.key_ref.as_str(), "format": format, "daily": request.daily });
        let asked = self
            .ask_change(
                tx,
                who,
                &member.account,
                "delivery",
                who.organisation,
                &payload,
            )
            .await?;
        let answer = SetDeliveryResponse {
            change_id: asked.id,
            state: crate::BusinessChangeState::Waiting,
            effective_at: asked.effective_at,
            content_hash: Some(asked.hash),
        };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.SetDelivery",
            "set_delivery",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_list_deliveries(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListDeliveries>,
        _: ListDeliveriesRequest,
    ) -> Result<ListDeliveriesResponse, Fault> {
        // Company software reads this list too (BUS-101, §10.2), by its own right.
        let names = names_of::<op::ListDeliveries>();
        let who = acting(admitted)?;
        let member = self.require_or_software(ctx, who, &names).await?;
        if crate::billing::covered(&member, &names, false).is_empty() {
            return Err(BusinessError::RightMissing.into());
        }
        let rows = ctx
            .read_boxed(|rx| {
                let account = &member.account;
                Box::pin(async move { rx.all::<DeliveryList>((account,)).await })
            })
            .await?;
        read_answer(&one_row(rows).ok_or(Fault::Damaged("answer"))?)
    }

    /// The job that delivers each day's statement, oldest first. After the first failure of an
    /// account and target nothing later goes, so that no day is passed over.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn deliver_due(&self, ctx: &mut Context) -> Result<usize, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.DeliverDue",
            "plan",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.DeliverDue"), |tx| {
            Box::pin(async move {
                tx.optional::<DeliveryPlan>(()).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let retry = crate::account::seconds(self.settings.delivery_retry)?;
        let open = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<DeliveryOpen>((retry,)).await }))
            .await?;
        let mut outcomes = Vec::new();
        let mut blocked = Vec::new();
        let mut delivered = 0_usize;
        for (id, organisation, target, address, key, format, wallet, day, overdue) in open {
            let line = (organisation.clone(), target.clone(), wallet.clone());
            if blocked.contains(&line) {
                continue;
            }
            let organisation =
                PartyId::parse(&organisation).map_err(|_| Fault::Damaged("party"))?;
            let file = self.statement_file(&id, &wallet, &day, &day, &format).await;
            let done = match file {
                Ok(content) => {
                    let parcel = Parcel {
                        id: &id,
                        organisation,
                        target: &target,
                        address_ref: &address,
                        key_ref: &key,
                        content: &content,
                    };
                    self.boundaries.step_boundary(Boundary::new(
                        "business.DeliverDue",
                        "deliver",
                        Moment::BeforeSending,
                    ));
                    self.billing.deliver(&parcel).await.is_ok()
                }
                Err(_) => false,
            };
            let told = !done && overdue && self.tell_failing(organisation, &id).await;
            if done {
                delivered = delivered.saturating_add(1);
            } else {
                blocked.push(line);
            }
            outcomes.push(json!({ "id": id, "done": done, "told": told }));
        }
        self.keep_outcomes(ctx, Value::Array(outcomes).to_string())
            .await?;
        Ok(delivered)
    }

    async fn tell_failing(&self, organisation: PartyId, id: &str) -> bool {
        self.boundaries.step_boundary(Boundary::new(
            "business.DeliverDue",
            "tell",
            Moment::BeforeSending,
        ));
        self.billing
            .tell_administrators(organisation, id)
            .await
            .is_ok()
    }

    async fn keep_outcomes(&self, ctx: &mut Context, outcomes: String) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "business.DeliverDue",
            "done",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.DeliverDue"), |tx| {
            let outcomes = &outcomes;
            Box::pin(async move {
                tx.optional::<DeliveryDone>((outcomes,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

fn insert(object: &mut Value, key: &str, value: Value) {
    if let Some(object) = object.as_object_mut() {
        object.insert(key.to_owned(), value);
    }
}
