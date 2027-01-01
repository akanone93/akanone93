// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The steps of a report: sent beside each other with the same key each time, repeated until
//! done, what was never tried first.

use core::time::Duration;
use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_contract::PersonalNote;
use kit_db::{At, Cause, Context, RowId};
use kit_ids::CaseId;
use kit_money::Money;
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::fault::Fault;
use crate::module::{TrustModule, party_of};
use crate::ports::Ports;
use crate::queries::{ClaimReportDue, ClaimReportSteps, KeepCase, LockReports, StepResult};
use crate::report_keep::{amount_of, keep_ask, record_money};
use crate::report_ports::{ReportAction, ReportDone, ReportOrder};
use crate::report_view::{Loaded, movement_id, report_id};
use crate::steps::PAGE;
use crate::stop::confirmed;
use crate::view::coded;
use crate::{TrustReportKind, TrustStopState};

const RUN: &str = "trust.RunReportSteps";

/// Report, number of the case, step and what it is about.
pub(crate) type Claimed = (RowId, i32, String, RowId);

/// What was found for a step.
pub(crate) struct Found {
    pub(crate) state: &'static str,
    pub(crate) reason: Option<String>,
    pub(crate) reference: Option<String>,
    pub(crate) kept: Option<(RowId, Money, At)>,
}

fn key(claim: &Claimed) -> Result<String, Fault> {
    let (report, case_no, step, target) = claim;
    Ok(match step.as_str() {
        // One for each payment, whatever report asks.
        "dispute" | "recall" | "notice" => format!("trust:{step}:{}", movement_id(*target)?),
        _ => format!(
            "trust:{}:{case_no}:{step}:{:032x}",
            report_id(*report)?,
            u128::from_be_bytes(*target.as_bytes())
        ),
    })
}

fn case_of(id: RowId) -> Result<CaseId, Fault> {
    CaseId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("case"))
}

impl<P: Ports> TrustModule<P> {
    /// What the person wrote with this report, or with one later fact of it.
    fn written(&self, loaded: &Loaded, report: RowId, fact: Option<RowId>) -> Option<PersonalNote> {
        let facts = loaded.facts.iter().filter(|f| f.1 == report);
        let texts: Vec<String> = facts
            .filter(|f| fact.is_none_or(|fact| f.0 == fact))
            .filter_map(|f| self.keys.open(&f.2, &f.3))
            .collect();
        let text: String = texts.join("\n").chars().take(10_000).collect();
        PersonalNote::parse(text).ok()
    }

    fn order(&self, loaded: &Loaded, claim: &Claimed) -> Result<Option<ReportOrder>, Fault> {
        let (report, _, step, target) = claim;
        let Some(action) = ReportAction::of(step) else {
            return Ok(None);
        };
        let found = loaded.rows.iter().find(|r| r.0 == *report);
        let found = found.ok_or(Fault::Damaged("report"))?;
        let payment = loaded
            .payments
            .iter()
            .find(|p| p.0 == *report && p.1 == *target);
        let earlier = loaded.cases.iter().rfind(|c| c.0 == *report).map(|c| c.1);
        let case = if action == ReportAction::Case {
            earlier
        } else {
            found.7
        };
        let joined = loaded.joined.iter().filter(|j| j.0 == *report);
        let kept = loaded
            .kept
            .iter()
            .find(|k| k.0 == *report && k.1 == *target);
        // A kept amount whose time is over is only looked at: staff may have prolonged it.
        let holds = found.4 == "open" || found.5.as_deref() == Some("confirmed");
        let action = match (action, kept) {
            (ReportAction::Release, Some(k)) if holds && k.2 == "kept" => ReportAction::KeptEnded,
            _ => action,
        };
        Ok(Some(ReportOrder {
            action,
            key: key(claim)?,
            report: report_id(*report)?,
            party: party_of(found.2)?,
            kind: coded(TrustReportKind::ALL, TrustReportKind::code, &found.3)?,
            movements: loaded.movements(*report)?,
            movement: payment.map(|p| movement_id(p.1)).transpose()?,
            payee: payment.and_then(|p| p.2).map(party_of).transpose()?,
            case: case.map(case_of).transpose()?,
            decide_by: found.9.0,
            joined: joined.map(|j| report_id(j.1)).collect::<Result<_, _>>()?,
            text: match action {
                ReportAction::Case => self.written(loaded, *report, None),
                ReportAction::Evidence => self.written(loaded, *report, Some(*target)),
                _ => None,
            },
            amount: payment.map(|p| amount_of(p.3, &p.4)).transpose()?,
            keep: kept
                .filter(|_| action == ReportAction::Keep)
                .map(keep_ask)
                .transpose()?,
        }))
    }

    /// The step `stop` is done when the stop of the party is confirmed.
    async fn stop_found(
        &self,
        ctx: &mut Context,
        loaded: &Loaded,
        report: RowId,
    ) -> Result<Option<Found>, Fault> {
        let found = loaded.rows.iter().find(|r| r.0 == report);
        let party = party_of(found.ok_or(Fault::Damaged("report"))?.2)?;
        let stop = self.present(ctx, party, None).await?;
        let (state, reason) = if stop.state == TrustStopState::None {
            ("not_possible", Some("stop_ended".to_owned()))
        } else if confirmed(&stop) {
            ("done", None)
        } else {
            return Ok(None);
        };
        Ok(Some(Found {
            state,
            reason,
            reference: None,
            kept: None,
        }))
    }

    /// Runs the unfinished steps of one report, or those of all reports that are due.
    pub(crate) async fn run_report_steps(
        &self,
        ctx: &mut Context,
        report: Option<RowId>,
        limit: Duration,
    ) -> Result<usize, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "trust.report_run",
            "run_report_steps 1",
            Moment::BeforeChange,
        ));
        let claimed: Vec<Claimed> = ctx
            .transaction_boxed(Cause::operation(RUN), |tx| {
                Box::pin(async move {
                    Ok::<_, Fault>(match report {
                        Some(report) => tx.all::<ClaimReportSteps>((report,)).await?,
                        None => tx.take::<ClaimReportDue>((PAGE,)).await?,
                    })
                })
            })
            .await?;
        if claimed.is_empty() {
            return Ok(0);
        }
        let mut ids: Vec<RowId> = claimed.iter().map(|c| c.0).collect();
        ids.sort_unstable_by_key(|id| *id.as_bytes());
        ids.dedup();
        let loaded = self.load(ctx, &ids).await?;
        let mut calls = JoinSet::new();
        for claim in &claimed {
            if claim.2 == "stop" {
                if let Some(found) = self.stop_found(ctx, &loaded, claim.0).await? {
                    self.record_report(ctx, claim, &found).await?;
                }
            } else if let Some(order) = self.order(&loaded, claim)? {
                let (ports, claim) = (Arc::clone(&self.ports), claim.clone());
                self.boundaries.step_boundary(Boundary::new(
                    "trust.report_run",
                    "run_report_steps 2",
                    Moment::BeforeSending,
                ));
                calls.spawn(P::beside(async move {
                    let answer = timeout(limit, ports.act(&order)).await;
                    (claim, answer.ok().flatten())
                }));
            }
        }
        while let Some(call) = calls.join_next().await {
            // A call that broke off stays unfinished and is sent again.
            let Ok((claim, Some(answer))) = call else {
                continue;
            };
            if let Some(found) = reached(&claim.2, &answer) {
                self.record_report(ctx, &claim, &found).await?;
            }
        }
        Ok(claimed.len())
    }

    async fn record_report(
        &self,
        ctx: &mut Context,
        claim: &Claimed,
        found: &Found,
    ) -> Result<(), Fault> {
        let (report, case_no, step, target) = claim;
        let (report, case_no, target) = (*report, *case_no, *target);
        let case = match (&**step, &found.reference) {
            ("case", Some(text)) => Some(CaseId::parse(text).map_err(|_| Fault::Damaged("case"))?),
            _ => None,
        };
        self.boundaries.step_boundary(Boundary::new(
            "trust.report_run",
            "record_report 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(RUN), |tx| {
            Box::pin(async move {
                tx.lock::<LockReports>(&[report]).await?;
                let reason = found.reason.as_deref();
                let reference = found.reference.as_deref();
                let params = (
                    report,
                    case_no,
                    &**step,
                    target,
                    found.state,
                    reason,
                    reference,
                );
                if tx.run::<StepResult>(params).await? == 1 {
                    record_money(tx, (report, step, target), found).await?;
                }
                if let Some(case) = case {
                    let case = RowId::new(case.to_bytes());
                    tx.run::<KeepCase>((report, case_no, case)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

/// The state that an answer gives a step; an answer that does not fit the step is none.
fn reached(step: &str, answer: &ReportDone) -> Option<Found> {
    let mut kept = None;
    let (state, reason, reference) = match answer {
        ReportDone::Kept {
            restriction,
            amount,
            ends_at,
        } if step == "keep" => {
            let digits: String = restriction.as_str().chars().filter(|c| *c != '-').collect();
            let id = u128::from_str_radix(&digits, 16).ok()?;
            kept = Some((RowId::new(id.to_be_bytes()), *amount, At(*ends_at)));
            ("done", None, None)
        }
        // `keep` is done only by what was kept, and nothing else knows such an answer.
        ReportDone::Kept { .. } => return None,
        ReportDone::Done | ReportDone::Referenced(_) if step == "keep" => return None,
        // A case is opened only when its ID is known.
        ReportDone::Referenced(made) if step == "case" => {
            CaseId::parse(&made.to_string()).ok()?;
            ("done", None, Some(made.to_string()))
        }
        _ if step == "case" => return None,
        ReportDone::Done => ("done", None, None),
        ReportDone::Referenced(made) => ("done", None, Some(made.to_string())),
        ReportDone::NotPossible(why) => ("not_possible", Some(why.as_str().to_owned()), None),
    };
    Some(Found {
        state,
        reason,
        reference,
        kept,
    })
}
