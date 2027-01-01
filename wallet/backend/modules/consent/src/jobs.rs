// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Work that goes on and survives a stop of the program: notices, deadlines, parts and the
//! sweep of what has passed.

use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_db::{At, Context, Reason, RowId, Tx};
use kit_jobs::{Job, Plan, Running, Task, Trouble};

use crate::fault::Fault;
use crate::give::TELL_RECEIVER;
use crate::module::{ConsentModule, cause};
use crate::once::row_of;
use crate::ports::{Outside, Person};
use crate::queries::{
    ExpiredFiles, FailParts, FileDeleted, FinishRequest, Grown, GuardianParties, LockRequest,
    Parts, Unconfirmed,
};
use crate::{ConsentPrivacyRequest, Storage};

const ALERT: Plan = Plan::new("consent.StaffAlert");
const DEADLINE: Plan = Plan::new("consent.Deadline").with_attempts(u32::MAX);
const PART_TIMEOUT: Plan = Plan::new("consent.PartTimeout").with_attempts(u32::MAX);
const BUILD_COPY: Plan = Plan::new("consent.BuildCopy").with_attempts(u32::MAX);
const INCIDENT_DUE: Plan = Plan::new("consent.IncidentDue").with_attempts(u32::MAX);
const FIND_AFFECTED: Plan = Plan::new("consent.FindAffected").with_attempts(u32::MAX);
const AGAIN: Reason = Reason::new("unconfirmed");
const PAGE: i32 = 100;

/// Puts something that a person must look at into the list of staff, once.
pub(crate) async fn alert(tx: &mut Tx<'_>, what: &'static str, id: &str) -> Result<(), Fault> {
    alert_person(tx, what, id, id).await
}

/// [`alert`] for one person, whom the content of the entry names.
pub(crate) async fn alert_person(
    tx: &mut Tx<'_>,
    what: &'static str,
    id: &str,
    content: &str,
) -> Result<(), Fault> {
    let (key, content) = (format!("{what}:{id}"), content.as_bytes());
    kit_jobs::report(tx, Storage, &ALERT, key, content, Reason::new(what)).await?;
    Ok(())
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Notice,
    Deadline,
    Parts,
    Copy,
    Incident,
    Affected,
}

/// One kind of job of the module.
struct Work {
    module: ConsentModule,
    outside: Arc<dyn Outside>,
    kind: Kind,
}

impl Job for Work {
    fn plan(&self) -> &Plan {
        match self.kind {
            Kind::Notice => &TELL_RECEIVER,
            Kind::Deadline => &DEADLINE,
            Kind::Parts => &PART_TIMEOUT,
            Kind::Copy => &BUILD_COPY,
            Kind::Incident => &INCIDENT_DUE,
            Kind::Affected => &FIND_AFFECTED,
        }
    }

    fn run<'a>(&'a self, ctx: &'a mut Context, task: &'a Task) -> Running<'a> {
        Box::pin(async move {
            let done = match self.kind {
                Kind::Notice => self.notice(ctx, task).await,
                Kind::Deadline => self.module.deadline(ctx, task).await.map(|()| true),
                Kind::Parts => self.module.part_timeout(ctx, task).await.map(|()| true),
                Kind::Copy => self.copy(ctx, task).await,
                Kind::Incident => self.module.incident_due(ctx, task).await.map(|()| true),
                Kind::Affected => {
                    let outside = &*self.outside;
                    self.module.find_affected(ctx, task, outside).await
                }
            };
            match done {
                Ok(true) => Ok(()),
                _ => Err(Trouble::Again(AGAIN)),
            }
        })
    }
}

fn row(id: &str) -> Result<RowId, Fault> {
    row_of(id).ok_or(Fault::invalid("requestId"))
}

pub(crate) fn content(task: &Task) -> Result<&str, Fault> {
    core::str::from_utf8(task.content()).map_err(|_| Fault::Damaged("job"))
}

impl Work {
    /// CNS-022: until the receiver confirms or the retry period ends; then staff are told.
    async fn notice(&self, ctx: &mut Context, task: &Task) -> Result<bool, Fault> {
        let mut words = content(task)?.split(' ');
        let (Some(receiver), Some(record), Some(until)) =
            (words.next(), words.next(), words.next())
        else {
            return Err(Fault::Damaged("job"));
        };
        let until: i64 = until.parse().map_err(|_| Fault::Damaged("job"))?;
        let confirmed = self.outside.tell_receiver(receiver, record).await;
        let now = self.module.clock.now().unix_millis();
        self.module.boundaries.step_boundary(Boundary::new(
            "consent.jobs",
            "notice 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.TellReceiver"), |tx| {
            Box::pin(async move {
                let over = now >= until;
                if !confirmed && !over {
                    return Ok(false);
                }
                if !confirmed {
                    alert(tx, "receiver_silent", record).await?;
                }
                task.finish(tx, Storage).await?;
                Ok::<_, Fault>(true)
            })
        })
        .await
    }

    /// CNS-045: the file is made outside; the request finishes only with every part there.
    async fn copy(&self, ctx: &mut Context, task: &Task) -> Result<bool, Fault> {
        let id = content(task)?;
        let Some(parts) = self.module.delivered(ctx, id).await? else {
            return Ok(true);
        };
        let Some(file) = self.outside.build_copy(id, &parts).await else {
            return Ok(false);
        };
        let lifetime = self.module.ports.settings().export_lifetime.as_millis();
        let lifetime = i64::try_from(lifetime).unwrap_or(i64::MAX);
        let (module, file) = (&self.module, &file);
        self.module.boundaries.step_boundary(Boundary::new(
            "consent.jobs",
            "copy 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.BuildCopy"), |tx| {
            Box::pin(async move {
                tx.lock::<LockRequest>(&[row(id)?]).await?;
                if module.stored(tx, id).await?.state == "running" {
                    tx.run::<FinishRequest>((id, Some(file.as_str()), lifetime))
                        .await?;
                    module.told_finished(tx, id).await?;
                }
                task.finish(tx, Storage).await?;
                Ok::<_, Fault>(true)
            })
        })
        .await
    }
}

impl ConsentModule {
    /// The jobs of the module, for the runner of the program.
    #[must_use]
    pub fn jobs(&self, outside: &Arc<dyn Outside>) -> Vec<Box<dyn Job>> {
        [
            Kind::Notice,
            Kind::Deadline,
            Kind::Parts,
            Kind::Copy,
            Kind::Incident,
            Kind::Affected,
        ]
        .into_iter()
        .map(|kind| {
            let work = Work {
                module: self.clone(),
                outside: Arc::clone(outside),
                kind,
            };
            let boxed: Box<dyn Job> = Box::new(work);
            boxed
        })
        .collect()
    }

    /// A moment at which somebody looks whether a notice of an incident has gone.
    pub(crate) async fn watch_notice(
        &self,
        tx: &mut Tx<'_>,
        key: String,
        content: &str,
        due: At,
    ) -> Result<(), Fault> {
        kit_jobs::add(tx, Storage, &INCIDENT_DUE, key, content.as_bytes(), due).await?;
        Ok(())
    }

    pub(crate) async fn find_later(&self, tx: &mut Tx<'_>, id: &str) -> Result<(), Fault> {
        let due = At(self.clock.now());
        kit_jobs::add(tx, Storage, &FIND_AFFECTED, id, id.as_bytes(), due).await?;
        Ok(())
    }

    /// CNS-044: staff see a new request, a reminder at each point and the deadline itself.
    pub(crate) async fn watch_deadline(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        deadline: At,
    ) -> Result<(), Fault> {
        alert(tx, "new_request", id).await?;
        let settings = self.ports.settings();
        for point in settings.reminder_points.into_iter().chain([100]) {
            let left = 100_u32.saturating_sub(u32::from(point));
            let before = settings.request_deadline.checked_div(100);
            let before = before.and_then(|d| d.checked_mul(left)).unwrap_or_default();
            let key = format!("{id}:{point}");
            let due = deadline.earlier(before);
            // Each point is a job of its own with its own moment.
            kit_jobs::add(tx, Storage, &DEADLINE, key, id.as_bytes(), due).await?;
        }
        Ok(())
    }

    pub(crate) async fn watch_parts(&self, tx: &mut Tx<'_>, id: &str) -> Result<(), Fault> {
        let due = At(self.clock.now()).later(self.ports.settings().part_timeout);
        kit_jobs::add(tx, Storage, &PART_TIMEOUT, id, id.as_bytes(), due).await?;
        Ok(())
    }

    pub(crate) async fn build_later(&self, tx: &mut Tx<'_>, id: &str) -> Result<(), Fault> {
        let due = At(self.clock.now());
        kit_jobs::add(tx, Storage, &BUILD_COPY, id, id.as_bytes(), due).await?;
        Ok(())
    }

    async fn deadline(&self, ctx: &mut Context, task: &Task) -> Result<(), Fault> {
        let id = content(task)?;
        self.boundaries.step_boundary(Boundary::new(
            "consent.jobs",
            "deadline 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.Deadline"), |tx| {
            Box::pin(async move {
                let state = self.stored(tx, id).await?.state;
                if !matches!(state.as_str(), "finished" | "refused") {
                    alert(tx, "request_due", task.key()).await?;
                }
                task.finish(tx, Storage).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// CNS-046: a part that did not come in time has failed, and the request waits.
    async fn part_timeout(&self, ctx: &mut Context, task: &Task) -> Result<(), Fault> {
        let id = content(task)?;
        self.boundaries.step_boundary(Boundary::new(
            "consent.jobs",
            "part_timeout 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.PartTimeout"), |tx| {
            Box::pin(async move {
                tx.lock::<LockRequest>(&[row(id)?]).await?;
                let state = self.stored(tx, id).await?.state;
                if state == "running" && tx.run::<FailParts>((id,)).await? > 0 {
                    let reason = "a module has not delivered its part";
                    self.move_to(tx, id, "waiting", None, Some(reason)).await?;
                    alert(tx, "part_missing", id).await?;
                }
                task.finish(tx, Storage).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The references of the parts, if the request runs and every part is there.
    async fn delivered(&self, ctx: &mut Context, id: &str) -> Result<Option<Vec<String>>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "consent.jobs",
            "delivered 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.BuildCopy"), |tx| {
            Box::pin(async move {
                if self.stored(tx, id).await?.state != "running" {
                    return Ok(None);
                }
                let rows = tx.all::<Parts>((id,)).await?;
                let mut parts = Vec::new();
                // The rows are read already; nothing is asked of the database here.
                for (module, state, sealed) in &rows {
                    let Some(sealed) = sealed.as_ref().filter(|_| state == "delivered") else {
                        return Ok(None);
                    };
                    parts.push(self.secrets.open(&format!("part:{id}:{module}"), sealed)?);
                }
                Ok::<_, Fault>((!parts.is_empty()).then_some(parts))
            })
        })
        .await
    }

    /// The next persons, in their order after this one, for whom a guardian has consented. The
    /// program asks whether they have come of age before it lets the job end those consents.
    ///
    /// # Errors
    ///
    /// The database did not answer.
    pub async fn wards(
        &self,
        ctx: &mut Context,
        after: &str,
        most: u32,
    ) -> Result<Vec<String>, kit_errors::GeneralError> {
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let rows = rx
                        .all::<GuardianParties>((Some(after), i64::from(most)))
                        .await?;
                    Ok::<_, Fault>(rows.into_iter().map(|(party,)| party).collect())
                })
            })
            .await;
        found.map_err(|_| kit_errors::GeneralError::DependencyUnavailable {
            after: core::time::Duration::from_secs(1),
        })
    }

    /// The whole work of the job: puts the versions of terms in force, which the database keeps
    /// once each, and then sweeps.
    ///
    /// # Errors
    ///
    /// As of its two parts; what was not done stays to be done.
    pub async fn tend(
        &self,
        ctx: &mut Context,
        terms: &[crate::ConsentTermsRequirement],
        outside: &dyn Outside,
    ) -> Result<(), kit_errors::GeneralError> {
        for terms in terms {
            self.boundaries.step_boundary(Boundary::new(
                "consent.jobs",
                "publish",
                Moment::BeforeChange,
            ));
            let published = ctx.transaction_boxed(cause("consent.PublishTerms"), |tx| {
                Box::pin(async move {
                    let published = self.publish_terms(tx, terms).await;
                    published.map_err(Fault::General)
                })
            });
            if let Err(fault) = published.await {
                return Err(match fault {
                    Fault::General(error) => error,
                    _ => kit_errors::GeneralError::DependencyUnavailable {
                        after: core::time::Duration::from_secs(1),
                    },
                });
            }
        }
        self.sweep(ctx, outside).await
    }

    /// Ends records whose time has passed, refuses requests whose identity was never
    /// confirmed, and deletes files that are no longer kept. The program calls it again and
    /// again; each part can be repeated.
    ///
    /// # Errors
    ///
    /// The database did not do the work; what was not done stays to be done.
    pub async fn sweep(
        &self,
        ctx: &mut Context,
        outside: &dyn Outside,
    ) -> Result<(), kit_errors::GeneralError> {
        let swept = async {
            self.boundaries.step_boundary(Boundary::new(
                "consent.jobs",
                "sweep 1",
                Moment::BeforeChange,
            ));
            let files = ctx
                .transaction_boxed(cause("consent.Sweep"), |tx| {
                    Box::pin(async move { self.sweep_rows(tx).await })
                })
                .await?;
            for (id, file) in files {
                let Some(file) = file else { continue };
                if outside.delete_file(&file).await {
                    let id = &id;
                    self.boundaries.step_boundary(Boundary::new(
                        "consent.jobs",
                        "sweep 2",
                        Moment::BeforeChange,
                    ));
                    ctx.transaction_boxed(cause("consent.Sweep"), |tx| {
                        Box::pin(async move {
                            tx.run::<FileDeleted>((id,)).await?;
                            Ok::<_, Fault>(())
                        })
                    })
                    .await?;
                }
            }
            Ok::<_, Fault>(())
        };
        swept
            .await
            .map_err(|_| kit_errors::GeneralError::DependencyUnavailable {
                after: core::time::Duration::from_secs(1),
            })
    }

    async fn sweep_rows(&self, tx: &mut Tx<'_>) -> Result<Vec<(String, Option<String>)>, Fault> {
        self.grow_up(tx).await?;
        self.watch_permits(tx).await?;
        self.expire(tx, PAGE).await?;
        let lifetime = self.ports.settings().identity_confirm_lifetime.as_millis();
        let lifetime = i64::try_from(lifetime).unwrap_or(i64::MAX);
        let rows = tx.all::<Unconfirmed>((lifetime, i64::from(PAGE))).await?;
        for (id,) in rows {
            tx.lock::<LockRequest>(&[row(&id)?]).await?;
            let request: ConsentPrivacyRequest = self.stored(tx, &id).await?.request;
            if request.state == crate::ConsentRequestState::Received {
                self.move_to(tx, &id, "refused", Some("identity_not_confirmed"), None)
                    .await?;
            }
        }
        Ok(tx.all::<ExpiredFiles>((i64::from(PAGE),)).await?)
    }
}

impl ConsentModule {
    /// CNS-074: who was a minor and is of age now has the grace to agree anew.
    async fn grow_up(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        let grace = self.ports.settings().majority_grace.as_millis();
        let grace = i64::try_from(grace).unwrap_or(i64::MAX);
        let mut after: Option<String> = None;
        loop {
            let params = (after.as_deref(), i64::from(PAGE));
            let rows = tx.all::<GuardianParties>(params).await?;
            let Some((last,)) = rows.last() else {
                return Ok(());
            };
            after = Some(last.clone());
            let grown: Vec<String> = rows
                .into_iter()
                .map(|(party,)| party)
                .filter(|party| {
                    let party = party.parse().ok();
                    party.and_then(|p| self.ports.person(p)) == Some(Person::Adult)
                })
                .collect();
            tx.optional::<Grown>((&grown, grace)).await?;
        }
    }

    /// SCR-163: staff are told 90 and 30 days before a permit ends, and when it has ended.
    async fn watch_permits(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        const DAY_MS: i64 = 86_400_000;
        let now = self.clock.now().unix_millis();
        // A few rows of a configuration document, each told at most once for each point.
        for (permit, until) in self.ports.permits() {
            let left = until.unix_millis().saturating_sub(now);
            let what = match left {
                ..=0 => "permit_ended",
                l if l <= 30_i64.saturating_mul(DAY_MS) => "permit_30",
                l if l <= 90_i64.saturating_mul(DAY_MS) => "permit_90",
                _ => continue,
            };
            alert(tx, what, &permit).await?;
        }
        Ok(())
    }
}
