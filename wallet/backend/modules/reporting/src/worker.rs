// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The background task of runs (RPT-010 to RPT-013, RPT-020 to RPT-023). A run is claimed,
//! its lines are taken once, compared and checked, and only then is a file made. Until the
//! one transaction that names the file, nothing of it can be read.

use std::collections::BTreeMap;

use aws_lc_rs::digest;
use kit_db::{Cause, Context, RowId, Tx};
use kit_ids::ReportId;

use crate::Unavailable;
use crate::model::{code, date, uuid_of};
use crate::queries::{self as q, Group};
use crate::render;
use crate::runs::{RunRow, Spec, data_set, load, taken_from};
use crate::seal::place;
use crate::{
    Alert, DataSet, Fault, ReportBlocked, ReportCheck, ReportError, ReportEvent, ReportFailed,
    ReportModule, ReportReady, ReportState, RuleTest,
};

/// How long a task has for a run before another takes it.
const LEASE_MILLIS: i64 = 900_000;
/// The plain bytes of one part of a file.
const PART: usize = 512 * 1024;

/// The file as it is made, part by part.
struct File {
    name: String,
    buffer: Vec<u8>,
    hash: digest::Context,
    parts: u32,
    size: usize,
}

impl File {
    fn new(name: String) -> Self {
        Self {
            name,
            buffer: Vec::new(),
            hash: digest::Context::new(&digest::SHA256),
            parts: 0,
            size: 0,
        }
    }

    fn push(&mut self, text: &str) {
        self.hash.update(text.as_bytes());
        self.size = self.size.saturating_add(text.len());
        self.buffer.extend_from_slice(text.as_bytes());
    }
}

struct Claimed {
    id: RowId,
    attempt: i32,
}

impl ReportModule {
    /// Does the oldest waiting run, if one may work now; returns it with what became of it.
    ///
    /// # Errors
    /// A database error or a port that does not answer. The run is taken again when its
    /// lease has passed.
    pub async fn work(
        &self,
        context: &mut Context,
    ) -> Result<Option<(ReportId, ReportState)>, Fault> {
        let Some(claimed) = self.claim(context).await? else {
            return Ok(None);
        };
        let (run, blocked) = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.TakeLines"), |tx| {
                let claimed = &claimed;
                Box::pin(async move { self.take_lines(tx, claimed).await })
            })
            .await?;
        let id = run.report_id()?;
        if let Some(reason) = blocked {
            self.block(context, &claimed, &run, reason).await?;
            return Ok(Some((id, ReportState::Blocked)));
        }
        let state = self.finish(context, &claimed, &run).await?;
        if state == ReportState::Ready && run.requested_by.starts_with("sch_") {
            self.notify(context, Some(claimed.id)).await?;
        }
        Ok(Some((id, state)))
    }

    async fn claim(&self, context: &mut Context) -> Result<Option<Claimed>, Fault> {
        let settings = self.settings();
        let most = i32::try_from(settings.concurrent_runs.clamp(1, 20)).unwrap_or(1);
        let attempts = i32::try_from(settings.max_attempts.clamp(1, 10)).unwrap_or(1);
        let now = self.now();
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.ClaimRun"), |tx| {
                Box::pin(async move {
                    let params = (now, most, LEASE_MILLIS, attempts);
                    let rows = tx.all::<q::Claim>(params).await?;
                    let mut claimed = None;
                    for (id, state, attempt) in rows {
                        if state == "running" {
                            claimed = Some(Claimed { id, attempt });
                        } else {
                            tell_stopped(tx, id, "attempts_used", false).await?;
                        }
                    }
                    Ok(claimed)
                })
            })
            .await
    }

    /// Takes the lines of the run, once, and says why the run is blocked, if it is.
    async fn take_lines(
        &self,
        tx: &mut Tx<'_>,
        claimed: &Claimed,
    ) -> Result<(RunRow, Option<String>), Fault> {
        let run = load(tx, claimed.id).await?.ok_or(Fault::Damaged("run"))?;
        let spec = run.spec()?;
        let set = data_set(&spec.data_set)?;
        if run.data_as_of.is_none() {
            let as_of = match self.data_time(tx, &spec).await {
                Ok(as_of) => as_of,
                Err(Fault::Refused(ReportError::DayNotClosed)) => {
                    return Ok((run, Some("day_not_closed".to_owned())));
                }
                Err(Fault::Refused(ReportError::DataNotCurrent)) => {
                    return Ok((run, Some("data_not_current".to_owned())));
                }
                Err(fault) => return Err(fault),
            };
            snapshot(tx, claimed.id, &spec, set).await?;
            let params = (claimed.id, claimed.attempt, as_of);
            if tx.run::<q::SetDataTime>(params).await? != 1 {
                return Err(Fault::Damaged("claim"));
            }
        }
        if spec.kind == "financial" && !self.agrees(tx, claimed.id, &spec, set).await? {
            return Ok((run, Some("ledger_differs".to_owned())));
        }
        let checks = self.evaluate(tx, claimed.id, &spec.checks).await?;
        let failed = checks.iter().find(|check| !check.passed);
        let reason = failed.map(|c| format!("{}_line_{}", c.rule.as_str(), c.line));
        let run = load(tx, claimed.id).await?.ok_or(Fault::Damaged("run"))?;
        Ok((run, reason))
    }

    /// Whether the lines give the totals that the ledger states for the same scope, to the
    /// minor unit.
    async fn agrees(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        spec: &Spec,
        set: &DataSet,
    ) -> Result<bool, Fault> {
        let groups: Vec<Group> = tx.all::<q::LineTotals>((id,)).await?;
        if groups.len() > 1000 {
            return Ok(false);
        }
        let by_category = spec.grouping.is_empty() && spec.columns.iter().any(|c| c == "category")
            || spec.grouping.iter().any(|g| g == "category");
        let key = |category: &str, currency: &str| {
            let category = if by_category { category } else { "" };
            (category.to_owned(), currency.to_owned())
        };
        let mut own = BTreeMap::<(String, String), i128>::new();
        for (category, currency, amount, _) in groups {
            let at = key(
                category.as_deref().unwrap_or(""),
                currency.as_deref().unwrap_or(""),
            );
            let sum = own.entry(at).or_insert(0);
            *sum = sum.saturating_add(i128::from(amount.unwrap_or(0)));
        }
        let from = date(taken_from(set, &spec.period_from, &spec.period_to))?;
        let to = date(&spec.period_to)?;
        let books = self.outside.books.totals(set.code, from, to).await?;
        let mut owner = BTreeMap::<(String, String), i128>::new();
        for total in books {
            if spec.category.as_ref().is_some_and(|c| *c != total.category) {
                continue;
            }
            let currency = total.currency.as_deref().unwrap_or("");
            let sum = owner.entry(key(&total.category, currency)).or_insert(0);
            *sum = sum.saturating_add(i128::from(total.minor_units.unwrap_or(0)));
        }
        Ok(own == owner)
    }

    /// The result of each rule over the lines of a run; a rule that is not known fails.
    pub(crate) async fn evaluate(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        rules: &[String],
    ) -> Result<Vec<ReportCheck>, Fault> {
        let settings = self.settings();
        let mut checks = Vec::new();
        for name in rules {
            let rule = settings.rules.iter().find(|rule| &rule.code == name);
            let (word, category) = match rule.map(|rule| &rule.test) {
                Some(RuleTest::NotEmpty) => ("not_empty", None),
                Some(RuleTest::NoNegative) => ("no_negative", None),
                Some(RuleTest::NoCategory(category)) => ("no_category", Some(category.as_str())),
                None => ("unknown", None),
            };
            let found = tx.optional::<q::CheckLines>((id, word, category)).await?;
            let (lines, first) = found.ok_or(Fault::Damaged("check"))?;
            let passed = match word {
                "unknown" => false,
                "not_empty" => lines > 0,
                _ => first.is_none(),
            };
            checks.push(ReportCheck {
                rule: code(name)?,
                passed,
                line: u64::try_from(first.unwrap_or(0)).unwrap_or(0),
            });
        }
        Ok(checks)
    }

    async fn block(
        &self,
        context: &mut Context,
        claimed: &Claimed,
        run: &RunRow,
        reason: String,
    ) -> Result<(), Fault> {
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.BlockRun"), |tx| {
                let reason = reason.clone();
                Box::pin(async move {
                    let params = (claimed.id, claimed.attempt, "blocked", &*reason);
                    if tx.run::<q::StopRun>(params).await? == 1 {
                        tell_stopped(tx, claimed.id, &reason, true).await?;
                    }
                    Ok(())
                })
            })
            .await?;
        if reason == "ledger_differs" {
            let alert = Alert::LedgerDiffers(run.report_id()?);
            self.outside.alerts.raise(alert).await?;
        }
        Ok(())
    }

    /// The row first, then the store: a part that the run does not keep is found by its row.
    async fn put_part(
        &self,
        context: &mut Context,
        claimed: &Claimed,
        file: &mut File,
        length: usize,
    ) -> Result<(), Fault> {
        let rest = file.buffer.split_off(length.min(file.buffer.len()));
        let plain = std::mem::replace(&mut file.buffer, rest);
        let sealed = self
            .outside
            .key
            .seal(&place(&file.name, file.parts), &plain)?;
        let reference = self.outside.files.reference().ok_or(Unavailable)?;
        let sum = digest::digest(&digest::SHA256, &sealed).as_ref().to_vec();
        let position = i32::try_from(file.parts).map_err(|_| Fault::Damaged("parts"))?;
        let row = (
            claimed.id,
            claimed.attempt,
            position,
            reference.clone(),
            sum,
        );
        let now = self.now();
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.StorePart"), |tx| {
                let (id, attempt, position, reference, sum) = row.clone();
                Box::pin(async move {
                    let params = (id, attempt, position, &*reference, &sum, now);
                    tx.run::<q::AddPart>(params).await?;
                    Ok(())
                })
            })
            .await?;
        let run = uuid_of(claimed.id);
        self.outside.files.put(&run, &reference, sealed).await?;
        file.parts = file.parts.checked_add(1).ok_or(Fault::Damaged("parts"))?;
        Ok(())
    }

    /// Makes the file page by page, so that the memory stays bounded.
    async fn write_file(
        &self,
        context: &mut Context,
        claimed: &Claimed,
        spec: &Spec,
        name: String,
    ) -> Result<(File, i64), Fault> {
        let mut file = File::new(name);
        file.push(&render::head(spec));
        let (id, mut after) = (claimed.id, 0_i64);
        loop {
            let rows = context
                .read_boxed::<_, Fault, _>(|rx| {
                    Box::pin(async move { Ok(rx.all::<q::Lines>((id, after)).await?) })
                })
                .await?;
            for row in &rows {
                file.push(&render::line(spec, row)?);
                after = row.0;
                while file.buffer.len() >= PART {
                    self.put_part(context, claimed, &mut file, PART).await?;
                }
            }
            if rows.len() < 1000 {
                break;
            }
        }
        if spec.kind == "financial" {
            let groups = context
                .read_boxed::<_, Fault, _>(|rx| {
                    Box::pin(async move { Ok(rx.all::<q::LineTotals>((id,)).await?) })
                })
                .await?;
            for total in crate::runs::per_currency(groups)? {
                let currency = total.total.currency().code();
                file.push(&render::total(spec, currency, total.total.minor_units())?);
            }
        }
        file.push(&render::foot(spec));
        if file.parts == 0 || !file.buffer.is_empty() {
            self.put_part(context, claimed, &mut file, PART).await?;
        }
        Ok((file, after))
    }

    async fn finish(
        &self,
        context: &mut Context,
        claimed: &Claimed,
        run: &RunRow,
    ) -> Result<ReportState, Fault> {
        let spec = run.spec()?;
        let name = format!("{}/{}", uuid_of(claimed.id), claimed.attempt);
        let (file, lines) = self.write_file(context, claimed, &spec, name).await?;
        let hash = file.hash.finish().as_ref().to_vec();
        let parts = i32::try_from(file.parts).map_err(|_| Fault::Damaged("parts"))?;
        let size = i64::try_from(file.size).map_err(|_| Fault::Damaged("size"))?;
        let lifetime = self
            .settings()
            .file_lifetime
            .as_secs()
            .clamp(86_400, 7_776_000);
        let lifetime = i64::try_from(lifetime)
            .unwrap_or(86_400)
            .saturating_mul(1000);
        let expires = self.now().saturating_add(lifetime);
        let made = (hash, lines, size, parts, file.name.clone(), expires);
        let done = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.FinishRun"), |tx| {
                let made = made.clone();
                Box::pin(async move { publish(tx, claimed, made).await })
            })
            .await?;
        if !done {
            // Cancelled, or taken by another task: what was made is thrown away.
            self.remove_parts_of(context, &file.name).await?;
            return Ok(ReportState::Cancelled);
        }
        Ok(ReportState::Ready)
    }
}

async fn snapshot(tx: &mut Tx<'_>, id: RowId, spec: &Spec, set: &DataSet) -> Result<(), Fault> {
    let detail = spec.grouping.is_empty();
    let by = |name: &str| {
        let list = if detail {
            &spec.columns
        } else {
            &spec.grouping
        };
        list.iter().any(|item| item == name)
    };
    let params = (
        id,
        set.code,
        taken_from(set, &spec.period_from, &spec.period_to),
        &*spec.period_to,
        detail,
        by("business_date"),
        by("category"),
        by("party_id"),
        by("residence"),
        spec.category.as_deref(),
        spec.party_id.as_deref(),
    );
    tx.run::<q::Snapshot>(params).await?;
    Ok(())
}

/// Names the file, with what it corrects (RPT-013). Returns false if the run is no longer
/// this task's.
async fn publish(
    tx: &mut Tx<'_>,
    claimed: &Claimed,
    made: (Vec<u8>, i64, i64, i32, String, i64),
) -> Result<bool, Fault> {
    let run = load(tx, claimed.id).await?.ok_or(Fault::Damaged("run"))?;
    if run.state != "running" || run.attempts != claimed.attempt {
        return Ok(false);
    }
    let previous = tx.optional::<q::PreviousRun>((claimed.id,)).await?;
    let (hash, lines, size, parts, name, expires) = made;
    // A file with the same bytes corrects nothing.
    let previous = previous.filter(|(_, sha)| *sha != hash).map(|(id, _)| id);
    let changed = match previous {
        Some(previous) => {
            tx.run::<q::InsertDifference>((claimed.id, previous))
                .await?
        }
        None => 0,
    };
    let changed = i64::try_from(changed).map_err(|_| Fault::Damaged("difference"))?;
    let params = (
        claimed.id,
        claimed.attempt,
        &hash,
        lines,
        size,
        parts,
        &*name,
        expires,
        previous,
        changed,
    );
    if tx.run::<q::FinishRun>(params).await? != 1 {
        return Err(Fault::General(kit_errors::GeneralError::ChangedMeanwhile));
    }
    let spec = run.spec()?;
    let event = ReportEvent::Ready(ReportReady {
        report_id: run.report_id()?,
        definition_code: code(&spec.definition_code)?,
        requester: requester(&run)?,
    });
    kit_events::write(tx, run.report_id()?, &event).await?;
    Ok(true)
}

fn requester(run: &RunRow) -> Result<kit_contract::EntityRef, Fault> {
    let parsed = kit_contract::EntityRef::parse(&run.requested_by);
    parsed.map_err(|_| Fault::Damaged("requester"))
}

/// Publishes `report.blocked` or `report.failed`.
async fn tell_stopped(
    tx: &mut Tx<'_>,
    id: RowId,
    reason: &str,
    blocked: bool,
) -> Result<(), Fault> {
    let run = load(tx, id).await?.ok_or(Fault::Damaged("run"))?;
    let report_id = run.report_id()?;
    let definition_code = code(&run.spec()?.definition_code)?;
    let reason_code = code(reason)?;
    let event = if blocked {
        ReportEvent::Blocked(ReportBlocked {
            report_id,
            definition_code,
            reason_code,
        })
    } else {
        ReportEvent::Failed(ReportFailed {
            report_id,
            definition_code,
            reason_code,
        })
    };
    kit_events::write(tx, report_id, &event).await?;
    Ok(())
}
