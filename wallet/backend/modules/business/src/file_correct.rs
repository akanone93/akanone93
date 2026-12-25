// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A line is corrected online or left out (BUS-037). A corrected line runs its checks again.

use kit_contract::{Admitted, Halt};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use kit_money::Money;
use serde_json::{Value, json};

use crate::access::{Acting, Member};
use crate::file_head::{Head, closed, mark};
use crate::module::{accept, acting, said};
use crate::once::Once;
use crate::orders::parsed;
use crate::queries::{CorrectTheLine, FileLine, FilePage, LeaveOut};
use crate::{
    BusinessError, BusinessModule, CorrectLineRequest, CorrectLineResponse, Fault, KnownLine, op,
};

const FLOW: &str = "business.CorrectLine";

/// What is asked of one line.
struct Asked {
    file: String,
    row: i32,
    note: Option<String>,
    target: Option<String>,
    amount: Option<Money>,
    reference: Option<String>,
    leave_out: bool,
}

impl Asked {
    fn of(request: &CorrectLineRequest) -> Result<Self, Fault> {
        let asked = Self {
            file: request.file_id.to_string(),
            row: i32::try_from(request.row).map_err(|_| Fault::invalid("row"))?,
            note: request.note_ref.as_ref().map(ToString::to_string),
            target: request.target_id.as_ref().map(ToString::to_string),
            amount: request.amount,
            reference: request.reference_ref.as_ref().map(ToString::to_string),
            leave_out: request.leave_out,
        };
        let changed = asked.target.is_some() || asked.amount.is_some() || asked.reference.is_some();
        if asked.leave_out == changed {
            return Err(Fault::invalid("leave_out"));
        }
        if asked.leave_out && asked.note.is_none() {
            return Err(Fault::invalid("note_ref"));
        }
        if asked.amount.is_some_and(|a| a.minor_units() <= 0) {
            return Err(Fault::invalid("amount"));
        }
        Ok(asked)
    }
}

enum Checked {
    Answered(Box<CorrectLineResponse>),
    Line(Value),
}

impl BusinessModule {
    pub(crate) async fn do_correct_line(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CorrectLine>,
        request: CorrectLineRequest,
    ) -> Result<CorrectLineResponse, Halt<BusinessError>> {
        let record = request.file_id.to_string();
        self.correct(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &record))
    }

    async fn correct(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CorrectLine>,
        request: CorrectLineRequest,
    ) -> Result<CorrectLineResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if request.invite {
            return self.invite(ctx, who, &once, &request).await;
        }
        let asked = Asked::of(&request)?;
        let checked = if asked.leave_out {
            None
        } else {
            match self.checked_again(ctx, who, &once, &asked).await? {
                Checked::Answered(first) => return Ok(*first),
                Checked::Line(line) => Some(line),
            }
        };
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "check_line", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            let (once, asked, checked) = (&once, &asked, &checked);
            Box::pin(async move {
                self.write_line(tx, who, once, asked, checked.as_ref())
                    .await
            })
        })
        .await
    }

    /// The answer shows a line: of a salary file only to who may see it (BUS-050).
    async fn may_change(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        file: &str,
        amount: Option<i64>,
    ) -> Result<(Member, Head), Fault> {
        let (member, found) = self.may_file(tx, who, file, amount).await?;
        if found.service() == "salary" {
            self.may_file_as(tx, who, file, amount, &["view"]).await?;
        }
        Ok((member, found))
    }

    /// Asks the person of a salary line who has no wallet to open one (BUS-052). The line
    /// stays faulty until a check finds a wallet or the line names a bank account.
    async fn invite(
        &self,
        ctx: &mut Context,
        who: Acting,
        once: &Once,
        request: &CorrectLineRequest,
    ) -> Result<CorrectLineResponse, Fault> {
        let changed = request.target_id.is_some()
            || request.amount.is_some()
            || request.reference_ref.is_some();
        if changed || request.leave_out {
            return Err(Fault::invalid("invite"));
        }
        let file = request.file_id.to_string();
        let row = i32::try_from(request.row).map_err(|_| Fault::invalid("row"))?;
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "check_line", Moment::BeforeChange));
        let (first, asked) = ctx
            .transaction_boxed(Cause::operation(FLOW), |tx| {
                let file = &file;
                Box::pin(async move {
                    if let Some(first) = once.first::<CorrectLineResponse>(tx).await? {
                        return Ok((Some(first), None));
                    }
                    let (_, found) = self.may_change(tx, who, file, None).await?;
                    if found.service() != "salary" || found.word("state") != "checked" {
                        return Err(BusinessError::OrderNotOpen.into());
                    }
                    let line = tx.optional::<FileLine>((file, row)).await?;
                    let line = parsed(&line.ok_or(Fault::not_found())?.0)?;
                    let person = PartyId::parse(said(&line, "target"));
                    let person = person.map_err(|_| Fault::invalid("row"))?;
                    Ok::<_, Fault>((None, Some((found.organisation()?, person))))
                })
            })
            .await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let (organisation, person) = asked.ok_or(Fault::Damaged("line"))?;
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "check_line", Moment::BeforeSending));
        self.file_work.invite(organisation, person).await?;
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "check_line", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            let file = &file;
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                self.may_change(tx, who, file, None).await?;
                let answer = shown_line(tx, file, row).await?;
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    async fn write_line(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        once: &Once,
        asked: &Asked,
        checked: Option<&Value>,
    ) -> Result<CorrectLineResponse, Fault> {
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let amount = asked.amount.map(Money::minor_units);
        let (member, _) = self.may_change(tx, who, &asked.file, amount).await?;
        let (account, file, row) = (&*member.account, &*asked.file, asked.row);
        let done = if let Some(line) = checked {
            let days = i32::try_from(self.settings.files.similar_days).unwrap_or(i32::MAX);
            let line = line.to_string();
            let params = (account, file, row, &*line, days);
            tx.optional::<CorrectTheLine>(params).await?.map(|d| d.0)
        } else {
            let note = asked.note.as_deref().unwrap_or_default();
            let params = (account, file, row, note);
            tx.optional::<LeaveOut>(params).await?.map(|d| d.0)
        };
        match done.as_deref() {
            Some("OK") => {}
            Some("NOT_FOUND") => return Err(Fault::not_found()),
            Some("NOT_OPEN") => return Err(BusinessError::OrderNotOpen.into()),
            Some("TOTAL") => return Err(Fault::invalid("amount")),
            _ => return Err(Fault::Damaged("outcome")),
        }
        let answer = shown_line(tx, file, row).await?;
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// The line with its new values, as the vault and the checks see it now.
    async fn checked_again(
        &self,
        ctx: &mut Context,
        who: Acting,
        once: &Once,
        asked: &Asked,
    ) -> Result<Checked, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "check_line", Moment::BeforeChange));
        let (first, read) = ctx
            .transaction_boxed(Cause::operation(FLOW), |tx| {
                Box::pin(async move {
                    if let Some(first) = once.first::<CorrectLineResponse>(tx).await? {
                        return Ok((Some(first), None));
                    }
                    let amount = asked.amount.map(Money::minor_units);
                    let (_, found) = self.may_change(tx, who, &asked.file, amount).await?;
                    if found.word("state") != "checked" {
                        return Err(closed(&found));
                    }
                    let known = self.known_line(tx, who, asked, &found).await?;
                    Ok::<_, Fault>((None, Some((found, known))))
                })
            })
            .await?;
        if let Some(first) = first {
            return Ok(Checked::Answered(Box::new(first)));
        }
        let (found, known) = read.ok_or(Fault::Damaged("line"))?;
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "check_line", Moment::BeforeSending));
        let lines = core::slice::from_ref(&known);
        let organisation = found.organisation()?;
        let payees = self
            .file_work
            .check_known(organisation, found.wallet()?, lines)
            .await?;
        let reference = known.reference_ref.as_deref();
        let line = mark(
            known.row,
            known.amount,
            payees.iter().find(|p| p.row == known.row),
            reference,
        );
        Ok(Checked::Line(line))
    }

    /// The old values of the line with the new ones over them.
    async fn known_line(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        asked: &Asked,
        found: &Head,
    ) -> Result<KnownLine, Fault> {
        let currency = found.money("total")?.currency();
        if asked.amount.is_some_and(|a| a.currency() != currency) {
            return Err(Fault::invalid("amount"));
        }
        let row = tx.optional::<FileLine>((&*asked.file, asked.row)).await?;
        let line = parsed(&row.ok_or(Fault::not_found())?.0)?;
        let old = line.get("amount").and_then(Value::as_i64);
        let amount = asked
            .amount
            .or(old.map(|units| Money::new(currency, units)));
        // The ceiling holds for what the line will say.
        let units = amount.map(Money::minor_units);
        self.may_file(tx, who, &asked.file, units).await?;
        let target = asked.target.clone();
        let target = target.unwrap_or_else(|| said(&line, "target").to_owned());
        if target.is_empty() {
            return Err(Fault::invalid("target_id"));
        }
        let reference = line.get("reference").and_then(Value::as_str);
        Ok(KnownLine {
            row: u32::try_from(asked.row).map_err(|_| Fault::invalid("row"))?,
            target,
            amount,
            reference_ref: asked.reference.clone().or(reference.map(str::to_owned)),
        })
    }
}

/// The line as `GetFile` shows it.
pub(crate) async fn shown_line(
    tx: &mut Tx<'_>,
    file: &str,
    row: i32,
) -> Result<CorrectLineResponse, Fault> {
    let shown = tx
        .optional::<FilePage>((file, row.saturating_sub(1), 1_i64))
        .await?;
    let shown = parsed(&shown.ok_or(Fault::Damaged("line"))?.0)?;
    let line = shown.get(0).cloned().ok_or(Fault::Damaged("line"))?;
    Ok(CorrectLineResponse {
        line: accept(json!(line))?,
    })
}
