// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stopping at once and restarting by two others (`MKT-019` to `MKT-021`).

use kit_contract::{Admitted, Code};
use kit_db::{Cause, Context, DbError, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MiniAppId, PartnerId};

use crate::module::{is_staff, one_staff, two_staff};
use crate::once::Once;
use crate::queries::{
    AddReport, AppOwner, JoinStoppers, LevelsAlert, LockApp, LockPartner, MarkResumed, ResumeApp,
    ResumeVersions, RollingConflict, StopApp, StopVersion, StopVersions, Stoppers, Window,
};
use crate::standing::removed;
use crate::{
    Alert, Fault, MarketError, MarketModule, ResumeMiniAppRequest, ResumeMiniAppResponse, Standing,
    StopMiniAppRequest, StopMiniAppResponse, Thresholds, op,
};

/// What a stop or a restart is about: exactly one of the three.
#[derive(Clone, Copy)]
enum Target {
    Partner(PartnerId),
    App(MiniAppId),
    Version(MiniAppId, i32),
}

fn target(
    partner: Option<PartnerId>,
    mini_app: Option<MiniAppId>,
    version: Option<u32>,
) -> Result<Target, Fault> {
    match (partner, mini_app, version) {
        (Some(partner), None, None) => Ok(Target::Partner(partner)),
        (None, Some(app), None) => Ok(Target::App(app)),
        (None, Some(app), Some(version)) => i32::try_from(version)
            .ok()
            .filter(|v| *v > 0)
            .map(|v| Target::Version(app, v))
            .ok_or(Fault::invalid("version_number")),
        _ => Err(Fault::invalid("mini_app_id")),
    }
}

/// What the parts of the institution count about a mini app in a span of time. No partner and
/// no customer sends one: the interface has no operation for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HealthReport {
    /// The name of the report; the same for a repeat, which then counts once.
    pub report_id: Code,
    /// The mini app.
    pub mini_app: MiniAppId,
    /// Calls.
    pub calls: u32,
    /// Calls that ended in an error.
    pub errors: u32,
    /// Complaints.
    pub complaints: u32,
}

/// Stops one version; the lock on its mini app is held by the caller.
pub(crate) async fn stop_version(
    tx: &mut Tx<'_>,
    app: &str,
    number: i32,
    by: &str,
    reason: &str,
) -> Result<bool, DbError> {
    let changed = tx.run::<StopVersion>((app, number, by)).await? > 0;
    if changed {
        removed(tx, app, Some(number), reason).await?;
    }
    Ok(changed)
}

impl MarketModule {
    async fn tell(
        &self,
        tx: &mut Tx<'_>,
        reason: &'static str,
        subject: &str,
    ) -> Result<(), Fault> {
        let alert = Alert {
            reason,
            subject: subject.to_owned(),
        };
        self.company.alert(tx, alert).await?;
        Ok(())
    }

    /// Stops a mini app with every version that serves.
    async fn stop_app(
        &self,
        tx: &mut Tx<'_>,
        app: &str,
        by: &str,
        reason: &str,
    ) -> Result<(), Fault> {
        let row = tx.optional::<LockApp>((app,)).await?;
        let (_, _, stoppers) = row.ok_or(MarketError::PartnerNotFound)?;
        tx.run::<StopApp>((app, by, reason)).await?;
        tx.run::<JoinStoppers>((app, by)).await?;
        tx.all::<StopVersions>((app, by)).await?;
        if stoppers.is_empty() {
            removed(tx, app, None, reason).await?;
            self.tell(tx, "mini_app_stopped", app).await?;
        }
        Ok(())
    }

    pub(crate) async fn stop(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StopMiniApp>,
        request: &StopMiniAppRequest,
    ) -> Result<StopMiniAppResponse, Fault> {
        let staff = is_staff(admitted);
        let (by, organisation) = if staff {
            (one_staff(admitted)?, None)
        } else {
            let (organisation, person) = self.acting(admitted, "company.partner.approve").await?;
            (person.to_string(), Some(organisation))
        };
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let what = target(
            request.partner_id,
            request.mini_app_id,
            request.version_number,
        )?;
        let reason = request.reason_code.as_str();
        if let Some(organisation) = organisation {
            // A partner stops only what is its own, and never itself as a whole.
            let (Target::App(app) | Target::Version(app, _)) = what else {
                return Err(Fault::not_allowed());
            };
            let row = tx.optional::<AppOwner>((&app.to_string(),)).await?;
            let (partner, ..) = row.ok_or(Fault::not_found())?;
            self.own_partner(tx, &partner, organisation).await?;
        }
        match what {
            Target::Partner(partner) => self.stop_partner(tx, partner, &by, reason).await?,
            Target::App(app) => self.stop_app(tx, &app.to_string(), &by, reason).await?,
            Target::Version(app, number) => {
                let app = app.to_string();
                let row = tx.optional::<LockApp>((&app,)).await?;
                row.ok_or(MarketError::PartnerNotFound)?;
                if !stop_version(tx, &app, number, &by, reason).await? {
                    return Err(MarketError::VersionNotApproved.into());
                }
                self.tell(tx, "version_stopped", &app).await?;
            }
        }
        let answer = StopMiniAppResponse {
            stopped_at: Instant::from_unix_millis(self.clock.now().unix_millis())
                .map_err(|_| Fault::Damaged("time"))?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    async fn stop_partner(
        &self,
        tx: &mut Tx<'_>,
        partner: PartnerId,
        by: &str,
        reason: &str,
    ) -> Result<(), Fault> {
        let id = partner.to_string();
        let row = tx.optional::<LockPartner>((&id,)).await?;
        let (_, state, ..) = row.ok_or(MarketError::PartnerNotFound)?;
        if !matches!(state.as_str(), "active" | "suspended") {
            return Err(Fault::changed());
        }
        self.suspend(tx, &id, (by, None), reason, &[by]).await
    }

    pub(crate) async fn resume(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ResumeMiniApp>,
        request: &ResumeMiniAppRequest,
    ) -> Result<ResumeMiniAppResponse, Fault> {
        let signers = two_staff(admitted)?;
        let what = target(
            request.partner_id,
            request.mini_app_id,
            request.version_number,
        )?;
        let mut standing = None;
        if let Target::Partner(partner) = what {
            let party = self.party_of(ctx, partner).await?;
            self.boundaries.step_boundary(Boundary::new(
                "market.ResumeMiniApp",
                "check_organisation",
                Moment::BeforeSending,
            ));
            standing = Some(self.outside.organisation(party).await?.standing);
        }
        let once = Once::of(admitted, request)?;
        let reason = request.reason_code.as_str();
        self.boundaries.step_boundary(Boundary::new(
            "market.ResumeMiniApp",
            "resume",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.ResumeMiniApp"), |tx| {
            let (once, signers) = (&once, &signers);
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                let by = (&*signers.0, &*signers.1);
                match what {
                    Target::Partner(partner) => {
                        self.resume_partner(tx, partner, standing, by, reason)
                            .await?;
                    }
                    Target::App(app) => self.resume_app(tx, &app.to_string(), by).await?,
                    Target::Version(app, number) => {
                        self.resume_version(tx, &app.to_string(), number, by)
                            .await?;
                    }
                }
                let answer = ResumeMiniAppResponse {
                    resumed_at: Instant::from_unix_millis(self.clock.now().unix_millis())
                        .map_err(|_| Fault::Damaged("time"))?,
                };
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    async fn resume_partner(
        &self,
        tx: &mut Tx<'_>,
        partner: PartnerId,
        standing: Option<Standing>,
        by: (&str, &str),
        reason: &str,
    ) -> Result<(), Fault> {
        let id = partner.to_string();
        let row = tx.optional::<LockPartner>((&id,)).await?;
        let (_, state, stoppers, overdue) = row.ok_or(MarketError::PartnerNotFound)?;
        if state != "suspended" {
            return Err(Fault::changed());
        }
        if standing != Some(Standing::Active) {
            return Err(Fault::not_allowed());
        }
        self.restore(tx, &id, &stoppers, overdue, by, reason).await
    }

    async fn resume_app(&self, tx: &mut Tx<'_>, app: &str, by: (&str, &str)) -> Result<(), Fault> {
        let row = tx.optional::<LockApp>((app,)).await?;
        let (_, _, stoppers) = row.ok_or(MarketError::PartnerNotFound)?;
        if stoppers.is_empty() {
            return Err(Fault::changed());
        }
        let versions = tx.all::<Stoppers>((app, 0)).await?;
        let all = versions.iter().flat_map(|row| row.0.iter());
        if stoppers
            .iter()
            .chain(all)
            .any(|one| one == by.0 || one == by.1)
        {
            return Err(Fault::not_allowed());
        }
        tx.run::<ResumeApp>((app, by.0, by.1)).await?;
        tx.all::<ResumeVersions>((app, 0, by.0, by.1)).await?;
        Ok(())
    }

    async fn resume_version(
        &self,
        tx: &mut Tx<'_>,
        app: &str,
        number: i32,
        by: (&str, &str),
    ) -> Result<(), Fault> {
        let row = tx.optional::<LockApp>((app,)).await?;
        let (_, _, app_stoppers) = row.ok_or(MarketError::PartnerNotFound)?;
        // The mini app is restarted before its versions.
        if !app_stoppers.is_empty() {
            return Err(MarketError::ServiceStopped.into());
        }
        let versions = tx.all::<Stoppers>((app, number)).await?;
        let (stoppers,) = versions.into_iter().next().ok_or(Fault::changed())?;
        if stoppers.iter().any(|one| one == by.0 || one == by.1) {
            return Err(Fault::not_allowed());
        }
        if tx
            .optional::<RollingConflict>((app, number))
            .await?
            .is_none_or(|r| r.0)
        {
            return Err(Fault::changed());
        }
        tx.all::<ResumeVersions>((app, number, by.0, by.1)).await?;
        tx.run::<MarkResumed>((app,)).await?;
        Ok(())
    }

    fn thresholds(&self, partner: &str) -> Thresholds {
        let own = PartnerId::parse(partner)
            .ok()
            .and_then(|id| self.settings.stop_by_partner.get(&id));
        own.copied().unwrap_or(self.settings.stop)
    }

    /// Takes a report and stops the mini app if the share of errors or the number of
    /// complaints in `market.stopWindow` is above its limit, with at least
    /// `market.stopMinCalls` calls (`MKT-021`). Says whether it has stopped it now.
    ///
    /// # Errors
    /// `WLT-2200` for an unknown mini app, `WLT-0002` for more errors than calls, and those
    /// of the database.
    pub async fn report_health(
        &self,
        ctx: &mut Context,
        report: &HealthReport,
    ) -> Result<bool, Fault> {
        if report.errors > report.calls || report.complaints > 1_000_000 {
            return Err(Fault::invalid("errors"));
        }
        self.boundaries.step_boundary(Boundary::new(
            "market.health",
            "report",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.health"), |tx| {
            Box::pin(async move { self.count(tx, report).await })
        })
        .await
    }

    async fn count(&self, tx: &mut Tx<'_>, report: &HealthReport) -> Result<bool, Fault> {
        let app = report.mini_app.to_string();
        // Reports of one mini app are counted one after the other.
        let row = tx.optional::<LockApp>((&app,)).await?;
        let (partner, _, stoppers) = row.ok_or(MarketError::PartnerNotFound)?;
        let values = (
            report.report_id.as_str(),
            &*app,
            i64::from(report.calls),
            i64::from(report.errors),
            i64::from(report.complaints),
        );
        let window = i64::from(self.settings.stop_window_seconds);
        if tx.run::<AddReport>(values).await? == 0 {
            return Ok(false);
        }
        // The service levels of the partner, over all its mini apps (`MKT-065`).
        let told = tx.optional::<LevelsAlert>((&partner, window)).await?;
        if told.ok_or(Fault::Damaged("levels"))?.0 {
            self.tell(tx, "service_level_missed", &partner).await?;
        }
        if !stoppers.is_empty() {
            return Ok(false);
        }
        let sums = tx.optional::<Window>((&app, window)).await?;
        let (calls, errors, complaints) = sums.ok_or(Fault::Damaged("window"))?;
        if calls < i64::from(self.settings.stop_min_calls) {
            return Ok(false);
        }
        let limits = self.thresholds(&partner);
        let share = i64::from(limits.error_share);
        let reason = if errors.saturating_mul(1_000_000) > calls.saturating_mul(share) {
            "health_errors"
        } else if complaints > i64::from(limits.complaints) {
            "health_complaints"
        } else {
            return Ok(false);
        };
        self.stop_app(tx, &app, "system", reason).await?;
        Ok(true)
    }

    async fn party_of(
        &self,
        ctx: &mut Context,
        partner: PartnerId,
    ) -> Result<kit_ids::PartyId, Fault> {
        let id = &partner.to_string();
        let row = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.optional::<crate::queries::PartnerOwner>((id,)).await })
            })
            .await?;
        let (party, _) = row.ok_or(MarketError::PartnerNotFound)?;
        kit_ids::PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))
    }
}
