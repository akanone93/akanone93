// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The system pages and the repeating and stopping of jobs (`OPS-080` to `OPS-083`). The
//! module shows codes that the parts report; it gives no way into any database.

use core::future::Future;

use kit_contract::{Admitted, Code, EntityRef, Halt, Principal};
use kit_db::{Cause, Context};
use kit_errors::{GeneralError, RecordId, ToRead, UnknownCode, Unresolved};
use kit_flow::{Boundary, Moment};
use kit_ids::{AuditEntryId, Instant};

use crate::OpsError;
use crate::fault::{DAMAGED, Fault, halt};
use crate::module::OpsModule;
use crate::once::Once;
use crate::peers::{ActFault, Down, Peers};
use crate::queries::{KeepValue, KnownValues};
use crate::{GetSystemStateRequest, GetSystemStateResponse, OpsSystemEntry};

/// The pages of `OPS-080`.
pub(crate) const AREAS: [&str; 10] = [
    "connectors",
    "failed_jobs",
    "failed_events",
    "schedules",
    "day_closing",
    "proofs",
    "configuration_releases",
    "feature_switches",
    "capacity",
    "service_levels",
];
const TRIES: u32 = 3;

/// One value of a system page as its source reports it.
#[derive(Debug, Clone)]
pub struct SystemValue {
    /// What it is about.
    pub name: Code,
    /// Its state.
    pub state: Code,
    /// The job or event that can be repeated or stopped.
    pub job: Option<EntityRef>,
}

/// The parts that run the cell.
pub trait System: Send + Sync {
    /// The values of one area.
    fn area(
        &self,
        pass: &Principal,
        area: &'static str,
    ) -> impl Future<Output = Result<Vec<SystemValue>, Down>> + Send;

    /// Repeats a failed job or event; a job that ran meanwhile is not run again.
    fn repeat_job(
        &self,
        pass: &Principal,
        job: &EntityRef,
        key: &str,
    ) -> impl Future<Output = Result<(), ActFault>> + Send;

    /// Stops a job or event; one that ran meanwhile stays as it ended.
    fn stop_job(
        &self,
        pass: &Principal,
        job: &EntityRef,
        key: &str,
    ) -> impl Future<Output = Result<(), ActFault>> + Send;

    /// Whether the environment is known to be `test` (`OPS-094`).
    fn is_test(&self) -> bool;
}

fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| DAMAGED)
}

impl<P: Peers> OpsModule<P> {
    /// The values of one area, or the last known ones as not known.
    pub(crate) async fn area_entries(
        &self,
        context: &mut Context,
        principal: &Principal,
        area: &'static str,
    ) -> Result<Vec<OpsSystemEntry>, Fault> {
        match self.peers.area(principal, area).await {
            Ok(values) => self.keep_values(context, area, values).await,
            Err(Down) => self.last_values(context, area).await,
        }
    }

    /// Shows what the source reported and keeps it as the last known.
    async fn keep_values(
        &self,
        context: &mut Context,
        area: &'static str,
        values: Vec<SystemValue>,
    ) -> Result<Vec<OpsSystemEntry>, Fault> {
        let mut names = Vec::new();
        let mut states = Vec::new();
        let mut jobs = Vec::new();
        for value in values.iter().take(1_000) {
            names.push(value.name.as_str().to_owned());
            states.push(value.state.as_str().to_owned());
            let job = value.job.as_ref().map(|j| j.as_str().to_owned());
            jobs.push(job.unwrap_or_default());
        }
        let boundary = Boundary::new("ops.KeepValues", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let at = context
            .transaction_boxed(Cause::operation("ops.GetSystemState"), |tx| {
                let (names, states) = (names.clone(), states.clone());
                let jobs = jobs.clone();
                Box::pin(async move {
                    let values = (area, &names[..], &states[..], &jobs[..]);
                    Ok::<_, Fault>(tx.optional::<KeepValue>(values).await?)
                })
            })
            .await?;
        let (at,) = at.ok_or(DAMAGED)?;
        let at = Instant::from_unix_millis(at).map_err(|_| DAMAGED)?;
        Ok(values
            .into_iter()
            .map(|value| OpsSystemEntry {
                name: value.name,
                state: value.state,
                job_id: value.job,
                seen_at: Some(at),
            })
            .collect())
    }

    /// The last known values, each shown as not known (`OPS-082`).
    async fn last_values(
        &self,
        context: &mut Context,
        area: &'static str,
    ) -> Result<Vec<OpsSystemEntry>, Fault> {
        let known = context
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<KnownValues>((area,)).await?) })
            })
            .await?;
        let unknown = |name: &str, seen_at| {
            Ok::<_, Fault>(OpsSystemEntry {
                name: code(name)?,
                state: code("not_known")?,
                job_id: None,
                seen_at,
            })
        };
        if known.is_empty() {
            return Ok(vec![unknown(area, None)?]);
        }
        known
            .into_iter()
            .map(|(name, at)| {
                let at = Instant::from_unix_millis(at).map_err(|_| DAMAGED)?;
                unknown(&name, Some(at))
            })
            .collect()
    }

    pub(crate) async fn system_state(
        &self,
        context: &mut Context,
        admitted: &Admitted<crate::op::GetSystemState>,
        request: GetSystemStateRequest,
    ) -> Result<GetSystemStateResponse, Fault> {
        let principal = admitted.principal();
        let wanted = request.area.as_ref().map(Code::as_str);
        if wanted == Some("training") {
            if !self.peers.is_test() {
                return Err(Fault::Own(OpsError::TrainingNotHere));
            }
            let entry = OpsSystemEntry {
                name: code("training")?,
                state: code("offered")?,
                job_id: None,
                seen_at: None,
            };
            return Ok(GetSystemStateResponse {
                entries: vec![entry],
            });
        }
        let areas: Vec<&'static str> = AREAS
            .into_iter()
            .filter(|area| wanted.is_none_or(|w| w == *area))
            .collect();
        if areas.is_empty() {
            let field = "area";
            return Err(Fault::General(GeneralError::InvalidRequest { field }));
        }
        let mut entries = Vec::new();
        for area in areas {
            entries.extend(self.area_entries(context, principal, area).await?);
        }
        Ok(GetSystemStateResponse { entries })
    }

    /// Records who asked for what and why, then asks the part under the key of the
    /// request. A lost answer stays unknown.
    pub(crate) async fn steer<O: kit_contract::Declared>(
        &self,
        context: &mut Context,
        admitted: &Admitted<O>,
        (operation, stop): (&'static str, bool),
        job: &EntityRef,
        reason: &Code,
    ) -> Result<(), Halt<OpsError>> {
        let principal = admitted.principal();
        let written = format!("{}\n{}", job.as_str(), reason.as_str());
        let once = Once::new(&*self.peers, admitted, written.as_bytes()).map_err(halt)?;
        let entry = self
            .entry(principal, operation, None)
            .subject(job.as_str())
            .reason(reason.as_str());
        let boundary = Boundary::new("ops.Steer", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation(operation), |tx| {
                let (once, entry) = (once.clone(), entry.clone());
                Box::pin(async move {
                    if !once.mark_only(tx).await? {
                        entry.write(tx).await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await
            .map_err(halt)?;
        let key = admitted.key().map(ToString::to_string);
        let key = key.ok_or(DAMAGED).map_err(halt)?;
        for _ in 0..TRIES {
            let answer = if stop {
                self.peers.stop_job(principal, job, &key).await
            } else {
                self.peers.repeat_job(principal, job, &key).await
            };
            match answer {
                Ok(()) => return Ok(()),
                Err(ActFault::Refused(refused)) => {
                    let entry = self
                        .entry(principal, operation, None)
                        .subject(job.as_str())
                        .refused(&refused.failure.code().to_string());
                    self.log(context, entry).await.map_err(halt)?;
                    return Err(Halt::Passed(refused));
                }
                Err(ActFault::Lost) => {}
            }
        }
        let call = AuditEntryId::new(&*self.clock, &*self.random).to_string();
        let record = RecordId::parse(&call).ok_or(DAMAGED).map_err(halt)?;
        let unknown = Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, ToRead::from(record));
        Err(Halt::Unknown(unknown))
    }
}
