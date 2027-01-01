// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The execution of an approved file (BUS-040 to BUS-043): one container under the ID of the
//! file, sent only if what is sent is what was approved.

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::file_head::{Head, container, head};
use crate::module::{About, whom};
use crate::module::{accept, said, tell};
use crate::orders::{parsed, tell_order};
use crate::queries::{
    BeginSend, LineResult, RefuseFile, ReturnFile, ScheduleFile, StartRelease, UncoveredFile,
};
use crate::release::kept;
use crate::{
    BusinessBulkChecked, BusinessBulkFinished, BusinessEvent, BusinessFileNotCovered,
    BusinessLineState, BusinessModule, Container, Fault, Taken,
};

const FLOW: &str = "business.DecideApproval";

/// Tells that every line of a file is final.
pub(crate) async fn tell_finished(
    tx: &mut kit_db::Tx<'_>,
    file: &str,
    done: Option<String>,
) -> Result<(), Fault> {
    let Some(text) = done else {
        return Ok(());
    };
    let done = parsed(&text)?;
    let account = said(&done, "account");
    let event = BusinessBulkFinished {
        party_ids: whom(tx, account, About::File(file)).await?,
        file_id: accept(json!(file))?,
        sums: done
            .get("sums")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .cloned()
            .map(accept)
            .collect::<Result<_, _>>()?,
    };
    tell(tx, account, BusinessEvent::BulkFinished(event)).await
}

impl BusinessModule {
    /// Sends the container of an approved order. Before its date, without cover or without an
    /// answer it waits; the worker asks again.
    pub(crate) async fn release_file(
        &self,
        ctx: &mut Context,
        order: &str,
        file: &str,
    ) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "decide_movement", Moment::BeforeChange));
        let (found, items) = ctx
            .transaction_boxed(Cause::operation(FLOW), |tx| {
                Box::pin(async move {
                    let found = head(tx, file, None).await?;
                    let items = container(tx, file, &found).await?;
                    Ok::<_, Fault>((found, items))
                })
            })
            .await?;
        // A charge is no container of payments: it goes line by line, and by its own rules.
        if found.word("kind") == "collections" {
            return self.debit_file(ctx, file).await;
        }
        let today = self.today();
        match found.word("state") {
            "approved" | "scheduled" => {
                let later = found.0.get("execute_on").and_then(Value::as_str);
                if later.is_some_and(|day| day > today.as_str()) {
                    return self.schedule(ctx, file).await;
                }
                if !self.still_so(ctx, order, &found, &items).await? {
                    return Ok(());
                }
            }
            "executing" => {}
            _ => return Ok(()),
        }
        self.send_file(ctx, order, &found, &items).await
    }

    async fn schedule(&self, ctx: &mut Context, file: &str) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "decide_movement", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            Box::pin(async move {
                tx.optional::<ScheduleFile>((file,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Price, content, suppliers and cover, as they are now (BUS-041, BUS-042).
    async fn still_so(
        &self,
        ctx: &mut Context,
        order: &str,
        found: &Head,
        items: &Container,
    ) -> Result<bool, Fault> {
        let organisation = found.organisation()?;
        self.boundaries.step_boundary(Boundary::new(
            FLOW,
            "decide_movement",
            Moment::BeforeSending,
        ));
        let price = self.file_work.price(organisation, items).await?;
        let fee = price.fee_total.minor_units();
        let same = price.content_hash == found.word("content_hash")
            && price.fee_total.currency() == items.total.currency()
            && fee <= found.number("fee")
            && found.0.get("supplier_bad").and_then(Value::as_bool) == Some(false);
        let file = items.file_id.as_str();
        if !same {
            self.boundaries.step_boundary(Boundary::new(
                FLOW,
                "decide_movement",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
                Box::pin(async move {
                    tx.optional::<ReturnFile>((file,)).await?;
                    // The creator is told that the file is to be checked again (BUS-041).
                    let count = |key| u32::try_from(found.number(key)).unwrap_or_default();
                    let event = BusinessBulkChecked {
                        party_ids: whom(tx, found.word("account"), About::File(file)).await?,
                        file_id: accept(json!(file))?,
                        good_count: count("good"),
                        warning_count: count("warnings"),
                        faulty_count: count("faulty"),
                    };
                    let event = BusinessEvent::BulkChecked(event);
                    tell(tx, found.word("account"), event).await
                })
            })
            .await?;
            return Ok(false);
        }
        let all = items.total.minor_units().checked_add(fee);
        let all = all.ok_or(Fault::Damaged("total"))?;
        let all = kit_money::Money::new(items.total.currency(), all);
        self.boundaries.step_boundary(Boundary::new(
            FLOW,
            "decide_movement",
            Moment::BeforeSending,
        ));
        if self
            .file_work
            .covered(organisation, items.wallet, all)
            .await?
        {
            return Ok(true);
        }
        let today = self.today();
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "decide_movement", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            let today = &today;
            Box::pin(async move {
                let done = tx.optional::<UncoveredFile>((file, today)).await?;
                match done.as_ref().map(|d| d.0.as_str()) {
                    Some("DISCARDED") => {
                        let told = json!({ "order": order, "account": found.word("account"),
                            "state": "withdrawn" });
                        tell_order(tx, &told).await?;
                    }
                    Some("TELL") => {
                        let file_id = accept(json!(file))?;
                        let event = BusinessFileNotCovered { file_id };
                        let event = BusinessEvent::FileNotCovered(event);
                        tell(tx, found.word("account"), event).await?;
                    }
                    _ => {}
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(false)
    }

    async fn send_file(
        &self,
        ctx: &mut Context,
        order: &str,
        found: &Head,
        items: &Container,
    ) -> Result<(), Fault> {
        let today = self.today();
        let file = items.file_id.as_str();
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "decide_movement", Moment::BeforeChange));
        let approvals = ctx
            .transaction_boxed(Cause::operation(FLOW), |tx| {
                let today = &today;
                Box::pin(async move {
                    let row = tx.optional::<StartRelease>((order, today)).await?;
                    let Some(text) = row.and_then(|row| row.0) else {
                        return Ok(None);
                    };
                    let sending = tx.optional::<BeginSend>((file,)).await?;
                    if !sending.is_some_and(|s| s.0) {
                        return Ok(None);
                    }
                    Ok::<_, Fault>(Some(text))
                })
            })
            .await?;
        let Some(text) = approvals else {
            return Ok(());
        };
        let approvals = parsed(&text)?;
        let approvals = kept(approvals.get("approvals").unwrap_or(&Value::Null))?;
        self.boundaries.step_boundary(Boundary::new(
            FLOW,
            "decide_movement",
            Moment::BeforeSending,
        ));
        let taken = self
            .file_work
            .submit_container(found.organisation()?, items, &approvals)
            .await?;
        let accepted = taken == Taken::Accepted;
        self.record_release(ctx, order, accepted).await?;
        if accepted {
            return Ok(());
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "decide_movement", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            Box::pin(async move {
                let done = tx.optional::<RefuseFile>((file,)).await?;
                tell_finished(tx, file, done.and_then(|d| d.0)).await
            })
        })
        .await
    }

    /// `movement` reports the state of one line of a file. A final state never changes.
    ///
    /// # Errors
    /// The database, or a state that `movement` does not report.
    pub async fn line_reported(
        &self,
        ctx: &mut Context,
        file: &str,
        row: u32,
        state: BusinessLineState,
        movement: &str,
        reason: Option<&str>,
    ) -> Result<(), Fault> {
        use BusinessLineState::{Completed, Failed, Pending, Refused};
        if !matches!(state, Pending | Completed | Failed | Refused) {
            return Err(Fault::invalid("state"));
        }
        let row = i32::try_from(row).map_err(|_| Fault::invalid("row"))?;
        self.boundaries.step_boundary(Boundary::new(
            "business.files",
            "line_result",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("business.files"), |tx| {
            Box::pin(async move {
                let params = (file, row, state.code(), movement, reason);
                let done = tx.optional::<LineResult>(params).await?;
                tell_finished(tx, file, done.and_then(|d| d.0)).await
            })
        })
        .await
    }
}
