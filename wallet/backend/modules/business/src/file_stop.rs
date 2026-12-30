// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stopping a file (BUS-045), and new files from lines of an earlier one (BUS-044).

use std::collections::BTreeMap;

use kit_contract::{Admitted, Halt};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::BulkFileId;
use kit_money::Money;
use serde_json::{Value, json};

use crate::access::Acting;
use crate::file_head::{Head, head, mark};
use crate::file_run::tell_finished;
use crate::module::{accept, acting, said};
use crate::once::Once;
use crate::orders::parsed;
use crate::queries::{CopyFile, CopyLines, PutLines, StopTheFile};
use crate::{
    BusinessError, BusinessModule, Fault, KnownLine, RepeatFailedLinesRequest,
    RepeatFailedLinesResponse, StopFileRequest, StopFileResponse, op,
};

const STOP: &str = "business.StopFile";
/// Who may stop: who may create such a file or decide on it.
const STOPPERS: [&str; 2] = ["create", "approve"];

/// The lines that a copy takes, with the keyed hash that each one had.
async fn copied(
    tx: &mut Tx<'_>,
    source: &str,
    failed: bool,
    found: &Head,
) -> Result<Vec<(KnownLine, String)>, Fault> {
    let currency = found.money("total")?.currency();
    let row = tx.optional::<CopyLines>((source, failed)).await?;
    let all = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
    let lines = all.as_array().ok_or(Fault::Damaged("answer"))?.iter();
    let lines = lines.map(|one| {
        let number = one.get("row").and_then(Value::as_u64);
        let number = number.and_then(|n| u32::try_from(n).ok());
        let units = one.get("amount").and_then(Value::as_i64);
        let line = KnownLine {
            row: number.ok_or(Fault::Damaged("row"))?,
            target: said(one, "target").to_owned(),
            amount: units.map(|units| Money::new(currency, units)),
            reference_ref: one
                .get("reference")
                .and_then(Value::as_str)
                .map(str::to_owned),
        };
        Ok((line, said(one, "hash").to_owned()))
    });
    lines.collect()
}

impl BusinessModule {
    pub(crate) async fn do_stop_file(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StopFile>,
        request: StopFileRequest,
    ) -> Result<StopFileResponse, Halt<BusinessError>> {
        let record = request.file_id.to_string();
        self.stop(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn stop(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StopFile>,
        request: StopFileRequest,
    ) -> Result<StopFileResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        let file = request.file_id.to_string();
        if let Some(done) = self.stop_step(ctx, who, &once, &file, None).await? {
            return Ok(done);
        }
        self.boundaries.step_boundary(Boundary::new(
            STOP,
            "cancel_container",
            Moment::BeforeChange,
        ));
        let organisation = ctx
            .transaction_boxed(Cause::operation(STOP), |tx| {
                let file = &file;
                Box::pin(async move {
                    let found = self.may_file_as(tx, who, file, None, &STOPPERS).await?;
                    found.1.organisation()
                })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            STOP,
            "cancel_container",
            Moment::BeforeSending,
        ));
        let rows = self.file_work.cancel_container(organisation, &file).await?;
        let rows: Vec<i32> = rows
            .into_iter()
            .filter_map(|r| i32::try_from(r).ok())
            .collect();
        let done = self.stop_step(ctx, who, &once, &file, Some(&rows)).await?;
        done.ok_or(Fault::changed())
    }

    /// One change of the database; nothing where `movement` has to be asked first.
    async fn stop_step(
        &self,
        ctx: &mut Context,
        who: Acting,
        once: &Once,
        file: &str,
        rows: Option<&[i32]>,
    ) -> Result<Option<StopFileResponse>, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(STOP, "stop_file", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(STOP), |tx| {
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(Some(first));
                }
                let (member, _) = self.may_file_as(tx, who, file, None, &STOPPERS).await?;
                let params = (&*member.account, file, rows);
                let row = tx.optional::<StopTheFile>(params).await?;
                let mut told = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
                match said(&told, "outcome") {
                    "OK" => {}
                    "ASK" => return Ok(None),
                    "NOT_FOUND" => return Err(Fault::not_found()),
                    "UNANSWERED" => return Err(Fault::unavailable()),
                    "NOT_STOPPABLE" => return Err(BusinessError::FileNotStoppable.into()),
                    "NOT_OPEN" => return Err(BusinessError::OrderNotOpen.into()),
                    _ => return Err(Fault::Damaged("outcome")),
                }
                if let Some(object) = told.as_object_mut() {
                    object.remove("outcome");
                }
                let answer: StopFileResponse = accept(told)?;
                if rows.is_some() {
                    let done = tx.optional::<crate::queries::FinishFile>((file,)).await?;
                    tell_finished(tx, file, done.and_then(|d| d.0)).await?;
                }
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(Some(answer))
            })
        })
        .await
    }

    pub(crate) async fn do_repeat_failed_lines(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RepeatFailedLines>,
        request: RepeatFailedLinesRequest,
    ) -> Result<RepeatFailedLinesResponse, Fault> {
        let who = acting(admitted)?;
        let source = request.file_id.to_string();
        let account = crate::access::member_in(tx, who, true).await?.account;
        let found = head(tx, &source, Some(&account)).await?;
        let lines = copied(tx, &source, true, &found).await?;
        let largest = lines.iter().filter_map(|(l, _)| l.amount);
        let largest = largest.map(Money::minor_units).max();
        self.may_file(tx, who, &source, largest).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.RepeatFailedLines",
            "repeat_lines",
            Moment::BeforeChange,
        ));
        let file = self.copy(tx, who, &account, &source, true).await?;
        accept(json!({ "fileId": file }))
    }

    /// The new file of a copy, or the one that stands for these lines already.
    pub(crate) async fn copy(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        account: &str,
        source: &str,
        failed: bool,
    ) -> Result<String, Fault> {
        let id = BulkFileId::new(&*self.clock, &*self.random).to_string();
        let person = who.person.to_string();
        let params = (account, source, &*id, &*person, failed);
        let row = tx.optional::<CopyFile>(params).await?;
        let told = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        match said(&told, "outcome") {
            "OK" => Ok(said(&told, "file").to_owned()),
            "NOT_FOUND" => Err(Fault::not_found()),
            "NOT_OPEN" => Err(BusinessError::OrderNotOpen.into()),
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    /// The check of a copy: every line again, and a receiver whose details have changed since
    /// is marked and not paid.
    pub(crate) async fn copy_in(
        &self,
        ctx: &mut Context,
        who: Acting,
        file: &str,
        found: &Head,
    ) -> Result<(), Fault> {
        let flow = "business.CheckFile";
        self.boundaries
            .step_boundary(Boundary::new(flow, "check_lines", Moment::BeforeChange));
        let lines = ctx
            .transaction_boxed(Cause::operation(flow), |tx| {
                Box::pin(async move {
                    let source = found.word("copy_of");
                    let failed = found.0.get("copy_failed").and_then(Value::as_bool);
                    copied(tx, source, failed == Some(true), found).await
                })
            })
            .await?;
        let known: Vec<KnownLine> = lines.iter().map(|(line, _)| line.clone()).collect();
        self.boundaries
            .step_boundary(Boundary::new(flow, "check_lines", Moment::BeforeSending));
        let organisation = found.organisation()?;
        let payees = self
            .file_work
            .check_known(organisation, found.wallet()?, &known)
            .await?;
        let payees: BTreeMap<u32, _> = payees.iter().rev().map(|p| (p.row, p)).collect();
        let marked = lines.iter().map(|(line, before)| {
            let reference = line.reference_ref.as_deref();
            let mut marked = mark(
                line.row,
                line.amount,
                payees.get(&line.row).copied(),
                reference,
            );
            if marked.get("target_hash").and_then(Value::as_str) != Some(before.as_str())
                && let Some(codes) = marked.get_mut("codes").and_then(Value::as_array_mut)
            {
                codes.push(json!("details_differ"));
            }
            marked
        });
        let marked = Value::Array(marked.collect()).to_string();
        let currency = found.money("total")?.currency();
        let days = i32::try_from(self.settings.files.similar_days).unwrap_or(i32::MAX);
        self.boundaries
            .step_boundary(Boundary::new(flow, "check_lines", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(flow), |tx| {
            let marked = &marked;
            Box::pin(async move {
                self.may_file(tx, who, file, None).await?;
                let params = (file, &**marked, currency.code(), days);
                tx.optional::<PutLines>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
