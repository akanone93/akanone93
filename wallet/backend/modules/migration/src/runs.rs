// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Uses and runs (§5.1): start, trial, approval and what staff read about a run.

use kit_contract::{Admitted, Code, Hash};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::MigrationRunId;
use serde_json::{Value, json};

use crate::common::{caller, locked, made, page, read_view, row_of, run_id, token, view};
use crate::fault::{DAMAGED, Fault};
use crate::module::MigrationModule;
use crate::once::Once;
use crate::queries::{
    AddControls, AddProof, Approve, InsertRun, InsertTotals, ListRuns, Quality, Rejections,
    RunExists, SetState, Startable, SumsMatch, TotalsMatch,
};
use crate::templates::template;
use crate::{
    ApproveRunRequest, ApproveRunResponse, GetErrorFileRequest, GetErrorFileResponse,
    GetQualityReportRequest, GetQualityReportResponse, ListRunsRequest, ListRunsResponse,
    MigrationError, MigrationRejection, MigrationRun, StartRunRequest, StartRunResponse,
    StartTrialRequest, StartTrialResponse, op,
};

const USES: [&str; 4] = ["first_start", "link_customers", "mode_change", "leaving"];

fn one_of<'a>(value: &'a Code, all: &[&str], field: &'static str) -> Result<&'a str, Fault> {
    let text = value.as_str();
    all.contains(&text)
        .then_some(text)
        .ok_or(Fault::invalid(field))
}

fn joined(codes: &[Code]) -> String {
    let all: Vec<&str> = codes.iter().map(Code::as_str).collect();
    all.join(",")
}

impl MigrationModule {
    pub(crate) async fn start(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StartRun>,
        request: StartRunRequest,
    ) -> Result<StartRunResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let used = one_of(&request.r#use, &USES, "use")?;
        let environments = ["test", "live_copy", "live"];
        let environment = one_of(&request.environment, &environments, "environment")?;
        if self.environments.of(environment).is_none() {
            return Err(Fault::General(GeneralError::FeatureDisabled));
        }
        let types = &request.object_types;
        let unknown = types.iter().any(|t| template(t.as_str()).is_none());
        let twice = (1..)
            .zip(types)
            .any(|(at, t)| types.iter().skip(at).any(|o| o == t));
        if types.is_empty() || unknown || twice {
            return Err(Fault::invalid("objectTypes"));
        }
        let totals = &request.control_totals;
        let odd = (1..).zip(totals).any(|(at, m)| {
            m.minor_units() < 0 || totals.iter().skip(at).any(|o| o.currency() == m.currency())
        });
        if odd {
            return Err(Fault::invalid("controlTotals"));
        }
        let trial_of = request.trial_of.map(row_of);
        if let Some(trial) = trial_of
            && tx.optional::<RunExists>((trial,)).await? != Some((true,))
        {
            return Err(Fault::General(GeneralError::NotFound));
        }
        let run = row_of(MigrationRunId::new(&*self.clock, &*self.random));
        let (types, segments) = (joined(types), joined(&request.segments));
        let (regions, by) = (joined(&request.regions), caller(admitted));
        let params = (
            run,
            used,
            environment,
            &*types,
            &*segments,
            &*regions,
            request.update,
            &*by,
            trial_of,
        );
        tx.run::<InsertRun>(params).await?;
        let totals: Vec<Value> = totals
            .iter()
            .map(|m| json!({"currency": m.currency().code(), "amount": m.minor_units()}))
            .collect();
        tx.run::<InsertTotals>((run, &Value::from(totals).to_string()))
            .await?;
        let controls = controls(&request)?;
        tx.run::<AddControls>((run, &controls)).await?;
        let run = view(tx, run).await?;
        once.keep(tx, StartRunResponse { run }).await
    }

    /// A live run needs both trials of the same files (MIG-002); a run of `test` or
    /// `live_copy` that passes here is one of them. The dry run of the check wrote the
    /// figures: no other module is called.
    pub(crate) async fn trial(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartTrial>,
        request: StartTrialRequest,
    ) -> Result<StartTrialResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        let id = row_of(request.run_id);
        let boundary = Boundary::new("migration.Trial", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("migration.StartTrial"), |tx| {
            let once = once.clone();
            Box::pin(async move {
                if let Some(first) = once.answer(tx).await? {
                    return Ok(first);
                }
                let run = locked(tx, id).await?;
                run.require(&["checked"])?;
                let (_, proven, _) = tx.optional::<Startable>((id,)).await?.ok_or(DAMAGED)?;
                if run.live() && !proven {
                    return Err(Fault::Own(MigrationError::TrialMissing));
                }
                if tx.optional::<TotalsMatch>((id,)).await? != Some((true,))
                    || tx.optional::<SumsMatch>((id, false)).await? != Some((true,))
                {
                    return Err(Fault::Own(MigrationError::BalanceMismatch));
                }
                // The proof is taken while the run is still checked.
                if !run.live() {
                    tx.run::<AddProof>((id, &run.environment)).await?;
                }
                tx.run::<SetState>((id, "trial", None)).await?;
                let run = view(tx, id).await?;
                once.keep(tx, StartTrialResponse { run }).await
            })
        })
        .await
    }

    /// A second person approves the run with the data quality report (MIG-004, MIG-015).
    pub(crate) async fn approve(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ApproveRun>,
        request: ApproveRunRequest,
    ) -> Result<ApproveRunResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let id = row_of(request.run_id);
        let run = locked(tx, id).await?;
        run.require(&["trial"])?;
        let by = caller(admitted);
        if by == run.prepared_by {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        if run.report_hash != request.report_hash.as_str() {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        let (_, proven, _) = tx.optional::<Startable>((id,)).await?.ok_or(DAMAGED)?;
        if run.live() && !proven {
            return Err(Fault::Own(MigrationError::TrialMissing));
        }
        // The database refuses the approval while a match is open.
        tx.run::<Approve>((id, &by))
            .await
            .map_err(|error| match error.general() {
                Some(general) => Fault::General(general),
                None => Fault::Own(MigrationError::RunState),
            })?;
        let run = view(tx, id).await?;
        once.keep(tx, ApproveRunResponse { run }).await
    }
}

/// The control sums of savings and points of the old system, as rows (MIG-038).
fn controls(request: &StartRunRequest) -> Result<String, Fault> {
    let savings = &request.savings_totals;
    let odd = (1..).zip(savings).any(|(at, m)| {
        m.minor_units() < 0
            || savings
                .iter()
                .skip(at)
                .any(|o| o.currency() == m.currency())
    });
    if odd {
        return Err(Fault::invalid("savingsTotals"));
    }
    let mut rows: Vec<Value> = savings
        .iter()
        .map(|m| {
            let code = format!("savings_{}", m.currency().code().to_lowercase());
            json!({"code": code, "value": m.minor_units()})
        })
        .collect();
    if let Some(points) = request.points_total {
        let points = i64::try_from(points).map_err(|_| Fault::invalid("pointsTotal"))?;
        rows.push(json!({"code": "points", "value": points}));
    }
    Ok(Value::from(rows).to_string())
}

pub(crate) async fn get(ctx: &mut Context, id: MigrationRunId) -> Result<MigrationRun, Fault> {
    let id = row_of(id);
    ctx.read_boxed(|rx| Box::pin(async move { read_view(rx, id).await }))
        .await
}

pub(crate) async fn list(
    ctx: &mut Context,
    request: ListRunsRequest,
) -> Result<ListRunsResponse, Fault> {
    let size = page(request.page_size);
    let before = match &request.cursor {
        Some(cursor) => {
            let id =
                MigrationRunId::parse(cursor.as_str()).map_err(|_| Fault::invalid("cursor"))?;
            Some(row_of(id))
        }
        None => None,
    };
    ctx.read_boxed(|rx| {
        Box::pin(async move {
            let ids: Vec<(RowId,)> = rx.all::<ListRuns>((before, size)).await?;
            let mut runs = Vec::new();
            for (id,) in &ids {
                runs.push(read_view(rx, *id).await?);
            }
            let full = i64::try_from(ids.len()).is_ok_and(|n| n == size);
            let next_cursor = match ids.last() {
                Some((last,)) if full => Some(token(&run_id(*last)?.to_string())?),
                _ => None,
            };
            Ok::<_, Fault>(ListRunsResponse { runs, next_cursor })
        })
    })
    .await
}

/// The registered code of a reason that has one of its own (MIG-012, MIG-014).
fn registered(reason: &str) -> Option<String> {
    let error = match reason {
        "reference_invalid" => MigrationError::ReferenceInvalid,
        "source_changed" => MigrationError::SourceChanged,
        _ => return None,
    };
    Some(kit_contract::registry::code(&error).to_string())
}

/// The error file: file, line, field and reason, never a value (MIG-011).
pub(crate) async fn error_file(
    ctx: &mut Context,
    request: GetErrorFileRequest,
) -> Result<GetErrorFileResponse, Fault> {
    let (id, size) = (row_of(request.run_id), page(request.page_size));
    let after = request.cursor.as_ref().map_or("-1.0..", |c| c.as_str());
    let mut parts = after.splitn(4, '.');
    let step = parts.next().and_then(|p| p.parse::<i16>().ok());
    let line = parts.next().and_then(|p| p.parse::<i32>().ok());
    let (field, reason) = (parts.next(), parts.next());
    let (Some(step), Some(line), Some(field), Some(reason)) = (step, line, field, reason) else {
        return Err(Fault::invalid("cursor"));
    };
    ctx.read_boxed(|rx| {
        Box::pin(async move {
            let params = (id, step, line, field, reason, size);
            let rows = rx.all::<Rejections>(params).await?;
            let full = i64::try_from(rows.len()).is_ok_and(|n| n == size);
            let next_cursor = match rows.last() {
                Some((step, _, line, field, reason)) if full => {
                    Some(token(&format!("{step}.{line}.{field}.{reason}"))?)
                }
                _ => None,
            };
            let lines = rows
                .iter()
                .map(|(_, object_type, line, field, reason)| {
                    let mut shown: MigrationRejection = made(
                        &json!({"objectType": object_type, "line": line, "field": field,
                            "reason": reason}),
                    )?;
                    let code = registered(reason).map(|code| Code::parse(&code));
                    shown.error_code = code.transpose().map_err(|_| DAMAGED)?;
                    Ok::<_, Fault>(shown)
                })
                .collect::<Result<_, _>>()?;
            Ok::<_, Fault>(GetErrorFileResponse { lines, next_cursor })
        })
    })
    .await
}

/// The data quality report as it was made by the check (MIG-015).
pub(crate) async fn quality(
    ctx: &mut Context,
    request: GetQualityReportRequest,
) -> Result<GetQualityReportResponse, Fault> {
    let id = row_of(request.run_id);
    let text = ctx
        .read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<Quality>((id,)).await?) })
        })
        .await?;
    let (text,) = text.ok_or(Fault::General(GeneralError::NotFound))?;
    if text.is_empty() {
        return Err(Fault::Own(MigrationError::RunState));
    }
    let report_hash = Hash::parse(&crate::secrets::sha256(text.as_bytes()));
    let report_hash = report_hash.map_err(|_| DAMAGED)?;
    let stored = serde_json::from_str::<Value>(&text).map_err(|_| DAMAGED)?;
    let fields = stored.get("fields").ok_or(DAMAGED)?;
    let mut response: GetQualityReportResponse =
        made(&json!({"fields": fields, "reportHash": report_hash.as_str()}))?;
    response.report_hash = report_hash;
    Ok(response)
}
