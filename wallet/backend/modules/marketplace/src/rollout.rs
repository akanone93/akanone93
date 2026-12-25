// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rollout and every way into a mini app (`MKT-012`, `MKT-016` to `MKT-018`, `MKT-022`).

use kit_contract::{Admitted, Hash};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{MiniAppId, PartyId};

use crate::module::{read_answer, session_party};
use crate::once::Once;
use crate::ports::code;
use crate::queries::{
    AppOwner, DueSteps, Gate, GoLive, LockApp, LockVersion, NextStep, Offered, RetireOlder,
    RollingOther, StartRollout, WaysOf,
};
use crate::standing::removed;
use crate::stop::stop_version;
use crate::{
    Alert, Fault, MarketError, MarketEvent, MarketMiniAppListed, MarketModule, MarketVersionState,
    OpenMiniAppRequest, OpenMiniAppResponse, StartRolloutRequest, StartRolloutResponse, op,
};

/// After this time the host asks again: well within the 60 s of `MKT-020`.
const RECHECK_SECONDS: u32 = 30;

/// The functions that a `web` mini app has from the host, and no other (`MKT-012`).
const WEB_FUNCTIONS: [&str; 3] = ["requestConsent", "requestPayment", "getProfile"];

/// The version that one person gets now.
#[derive(Clone)]
pub(crate) struct Offer {
    pub(crate) partner: String,
    pub(crate) number: i32,
    pub(crate) artifact: String,
    pub(crate) age_limit: i32,
    pub(crate) scopes: Vec<String>,
    addresses: Vec<String>,
    capabilities: Vec<String>,
    hours: String,
    kind: String,
}

/// Whether the weekly hours hold this moment; no hours mean always.
fn is_open(hours: &str, local_millis: i64) -> Result<bool, Fault> {
    let hours: Vec<serde_json::Value> =
        serde_json::from_str(hours).map_err(|_| Fault::Damaged("hours"))?;
    if hours.is_empty() {
        return Ok(true);
    }
    // 1970-01-01 was a Thursday, the fourth day of the week.
    let day = local_millis
        .div_euclid(86_400_000)
        .saturating_add(3)
        .rem_euclid(7)
        .saturating_add(1);
    let minute = local_millis.div_euclid(60_000).rem_euclid(1440);
    let number =
        |v: &serde_json::Value, name: &str| v.get(name).and_then(serde_json::Value::as_i64);
    Ok(hours.iter().any(|h| {
        number(h, "day") == Some(day)
            && number(h, "opensMinute").is_some_and(|from| from <= minute)
            && number(h, "closesMinute").is_some_and(|to| minute < to)
    }))
}

impl MarketModule {
    /// The one gate of every way into a mini app. It locks partner, mini app and versions
    /// against a stop, so that a stop either comes first or waits. A mini app that is unknown
    /// or has never been published is refused without saying which.
    pub(crate) async fn offered(
        &self,
        tx: &mut Tx<'_>,
        mini_app: &str,
        person: PartyId,
    ) -> Result<Offer, Fault> {
        let gate = tx.optional::<Gate>((mini_app,)).await?;
        let (partner, state, stopped) = gate.ok_or(Fault::not_found())?;
        let person = person.to_string();
        let versions = tx.all::<Offered>((mini_app, &person)).await?;
        if versions.is_empty() {
            return Err(Fault::not_found());
        }
        let halted = stopped || state != "active" || versions.iter().any(|v| v.1 == "stopped");
        let serving = versions.into_iter().find(|v| v.2);
        match serving {
            Some(v) if !stopped && state == "active" => Ok(Offer {
                partner,
                number: v.0,
                artifact: v.3,
                age_limit: v.4,
                scopes: v.8,
                addresses: v.5,
                capabilities: v.6,
                hours: v.7,
                kind: v.9,
            }),
            _ if halted => Err(MarketError::ServiceStopped.into()),
            _ => Err(MarketError::VersionNotApproved.into()),
        }
    }

    /// Whether this person may still use this version, for every request for data or a payment
    /// and at the submission of a payment (`MKT-022`). The caller does its change in the same
    /// transaction; a payment already submitted is not asked about again.
    ///
    /// # Errors
    /// `WLT-2203` after a stop, `WLT-2225` for another version.
    pub async fn may_use(
        &self,
        tx: &mut Tx<'_>,
        person: PartyId,
        mini_app: MiniAppId,
        version: u32,
    ) -> Result<(), Fault> {
        let offer = self.offered(tx, &mini_app.to_string(), person).await?;
        if u32::try_from(offer.number).ok() != Some(version) {
            return Err(MarketError::VersionNotApproved.into());
        }
        Ok(())
    }

    /// The same for a call of a `web` mini app: only the three functions of the host, and only
    /// from a listed origin of the version that is served (`MKT-012`).
    ///
    /// # Errors
    /// Those of [`may_use`](Self::may_use), and `WLT-2230`.
    pub async fn may_call(
        &self,
        tx: &mut Tx<'_>,
        person: PartyId,
        mini_app: MiniAppId,
        version: u32,
        origin: &str,
        function: &str,
    ) -> Result<(), Fault> {
        let offer = self.offered(tx, &mini_app.to_string(), person).await?;
        if u32::try_from(offer.number).ok() != Some(version) {
            return Err(MarketError::VersionNotApproved.into());
        }
        let listed = offer.addresses.iter().any(|a| a == origin);
        if !listed || !WEB_FUNCTIONS.contains(&function) {
            return Err(MarketError::PartnerRequestRefused.into());
        }
        Ok(())
    }

    pub(crate) async fn open(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::OpenMiniApp>,
        request: &OpenMiniAppRequest,
    ) -> Result<OpenMiniAppResponse, Fault> {
        let person = session_party(admitted)?;
        let app = request.mini_app_id.to_string();
        let offer = self.current(ctx, &app, person).await?;
        self.check_age(person, offer.age_limit).await?;
        self.check_served(ctx, request, &offer).await?;
        let once = Once::of(admitted, request)?;
        self.boundaries.step_boundary(Boundary::new(
            "market.OpenMiniApp",
            "open",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.OpenMiniApp"), |tx| {
            let (once, app, offer) = (&once, &app, &offer);
            Box::pin(async move {
                // The gate comes first: after a stop, not even a repeat opens.
                let now = self.offered(tx, app, person).await?;
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                if now.number != offer.number || now.artifact != offer.artifact {
                    return Err(Fault::changed());
                }
                let mut answer = self.opening(&now)?;
                let ways = tx.optional::<WaysOf>((&now.partner,)).await?;
                let (contact, complaints) = ways.ok_or(Fault::Damaged("partner"))?;
                answer.contact_ref = contact.as_deref().and_then(code);
                answer.complaint_channel_ref = complaints.as_deref().and_then(code);
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    /// What the person gets now, read before anybody outside is asked.
    async fn current(&self, ctx: &mut Context, app: &str, person: PartyId) -> Result<Offer, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.OpenMiniApp",
            "gate",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.OpenMiniApp"), |tx| {
            Box::pin(async move { self.offered(tx, app, person).await })
        })
        .await
    }

    /// A person whose age is not known is below every limit (`MKT-018`).
    async fn check_age(&self, person: PartyId, limit: i32) -> Result<(), Fault> {
        let limit = u32::try_from(limit).map_err(|_| Fault::Damaged("age limit"))?;
        if limit == 0 {
            return Ok(());
        }
        self.boundaries.step_boundary(Boundary::new(
            "market.OpenMiniApp",
            "age",
            Moment::BeforeSending,
        ));
        match self.outside.age(person).await? {
            Some(age) if age >= limit => Ok(()),
            _ => Err(MarketError::AgeLimit.into()),
        }
    }

    /// What the platform serves must be what was approved (`MKT-017`). The hash that a host
    /// sends stops nothing by itself: a stranger could send any. It is checked with the
    /// platform, and only a confirmed difference stops the version.
    async fn check_served(
        &self,
        ctx: &mut Context,
        request: &OpenMiniAppRequest,
        offer: &Offer,
    ) -> Result<(), Fault> {
        let version = u32::try_from(offer.number).map_err(|_| Fault::Damaged("number"))?;
        self.boundaries.step_boundary(Boundary::new(
            "market.OpenMiniApp",
            "served",
            Moment::BeforeSending,
        ));
        let served = self.outside.served(request.mini_app_id, version).await?;
        let approved = |hash: &Hash| hash.to_string() == offer.artifact;
        let differs = served.as_ref().is_some_and(|hash| !approved(hash));
        let claimed = request.served_artifact.as_ref();
        if served.is_some() && !differs && claimed.is_none_or(approved) {
            return Ok(());
        }
        if served.is_some() {
            let app = request.mini_app_id.to_string();
            self.served_differs(ctx, &app, offer.number, differs)
                .await?;
        }
        Err(MarketError::VersionNotApproved.into())
    }

    /// Tells staff, and stops the version if the platform confirms the difference.
    async fn served_differs(
        &self,
        ctx: &mut Context,
        app: &str,
        number: i32,
        confirmed: bool,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.OpenMiniApp",
            "stop_served",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.OpenMiniApp"), |tx| {
            Box::pin(async move {
                let mut reason = "host_reports_other_artifact";
                if confirmed {
                    reason = "served_artifact_differs";
                    tx.optional::<LockApp>((app,)).await?;
                    stop_version(tx, app, number, "system", reason).await?;
                }
                let alert = Alert {
                    reason,
                    subject: app.to_owned(),
                };
                self.company.alert(tx, alert).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    fn opening(&self, offer: &Offer) -> Result<OpenMiniAppResponse, Fault> {
        let local = i64::from(self.settings.utc_offset_minutes)
            .saturating_mul(60_000)
            .saturating_add(self.clock.now().unix_millis());
        let answer = serde_json::json!({
            "open": is_open(&offer.hours, local)?,
            "versionNumber": offer.number,
            "artifact": offer.artifact,
            "kind": format!("MARKET_MINI_APP_KIND_{}", offer.kind.to_ascii_uppercase()),
            "partnerId": offer.partner,
            "addresses": offer.addresses,
            "capabilities": offer.capabilities,
            "openingHours": serde_json::from_str::<serde_json::Value>(&offer.hours)
                .map_err(|_| Fault::Damaged("hours"))?,
            "recheckSeconds": RECHECK_SECONDS,
        });
        read_answer(&answer.to_string())
    }

    pub(crate) async fn start_rollout(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StartRollout>,
        request: &StartRolloutRequest,
    ) -> Result<StartRolloutResponse, Fault> {
        let (organisation, _) = self.acting(admitted, "company.partner.approve").await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let app = request.mini_app_id.to_string();
        // Partner before mini app: the one order of the locks.
        let owner = tx.optional::<AppOwner>((&app,)).await?;
        let (partner, ..) = owner.ok_or(Fault::not_found())?;
        self.serving_partner(tx, &partner, organisation).await?;
        let row = tx.optional::<LockApp>((&app,)).await?;
        let (.., stoppers) = row.ok_or(Fault::not_found())?;
        if !stoppers.is_empty() {
            return Err(MarketError::ServiceStopped.into());
        }
        let number = i32::try_from(request.version_number).map_err(|_| Fault::changed())?;
        let row = tx.optional::<LockVersion>((&app, number)).await?;
        if row.is_none_or(|(state, ..)| state != "approved") {
            return Err(MarketError::VersionNotApproved.into());
        }
        if tx
            .optional::<RollingOther>((&app,))
            .await?
            .is_none_or(|r| r.0)
        {
            return Err(Fault::changed());
        }
        let steps = &self.settings.rollout_steps;
        let step_time = i64::from(self.settings.step_seconds);
        tx.run::<StartRollout>((&app, number, &steps[..], step_time))
            .await?;
        let first = steps.first().and_then(|s| kit_money::Ppm::new(*s).ok());
        let answer = StartRolloutResponse {
            state: MarketVersionState::RollingOut,
            share: first.ok_or(Fault::Damaged("steps"))?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// Takes every rollout whose step has had its time one step further, at most 100 in one
    /// run; a version that has held the full share becomes `live`. Time is that of the
    /// database. Says how many have moved.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn advance_rollouts(&self, ctx: &mut Context) -> Result<usize, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.rollout",
            "advance",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.rollout"), |tx| {
            Box::pin(async move {
                let due = tx.all::<DueSteps>((100,)).await?;
                for (app, number, share) in &due {
                    if *share < 1_000_000 {
                        tx.run::<NextStep>((app, *number)).await?;
                    } else {
                        self.go_live(tx, app, *number).await?;
                    }
                }
                Ok::<_, Fault>(due.len())
            })
        })
        .await
    }

    /// The new version is live, and every older one that served is retired.
    async fn go_live(&self, tx: &mut Tx<'_>, app: &str, number: i32) -> Result<(), Fault> {
        for (older,) in tx.all::<RetireOlder>((app, number)).await? {
            removed(tx, app, Some(older), "replaced").await?;
        }
        if tx.run::<GoLive>((app, number)).await? == 0 {
            return Ok(());
        }
        let event = MarketEvent::MiniAppListed(MarketMiniAppListed {
            mini_app_id: MiniAppId::parse(app).map_err(|_| Fault::Damaged("mini app"))?,
            version: u32::try_from(number).map_err(|_| Fault::Damaged("number"))?,
            reason_code: None,
        });
        kit_events::write(tx, app, &event).await?;
        Ok(())
    }
}
