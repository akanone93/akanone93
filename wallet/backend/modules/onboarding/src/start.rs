// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Starting, resuming, upgrading and cancelling an application.

use kit_contract::{Admitted, Caller, Channel};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::Boundary;
use kit_ids::ApplicationId;

use crate::app::{App, application_of, instant, lock_app, row, steps, stored_journey, with_added};
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::once::Once;
use crate::ports::{Pack, Ports};
use crate::queries::{
    AddApplication, CopySteps, CountAttempt, CurrentJourney, FindOpen, FindPartyOpen, Moment,
    OpenReview, PutCode, PutStep, StillMinor,
};
use crate::rules::{higher, is_phone, masked, new_code};
use crate::views::{owns, state_only, view};
use crate::{
    CancelApplicationRequest, CancelApplicationResponse, OnboardingChannel, OnboardingError,
    OnboardingKind, OnboardingState, ResumeRequest, ResumeResponse, StartRequest, StartResponse,
    StartUpgradeRequest, StartUpgradeResponse, Within, op, tell,
};

/// What a `Start` needs inside its transaction.
struct Beginning {
    once: Once,
    kind: OnboardingKind,
    /// The guardian, for a minor.
    acting: Option<String>,
    pack: Pack,
    id: ApplicationId,
    level: String,
    phone: String,
    device: String,
    code: String,
}

impl<P: Ports> OnboardingModule<P> {
    pub(crate) async fn start_application(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Start>,
        request: StartRequest,
    ) -> Result<StartResponse, Fault> {
        match request.kind {
            OnboardingKind::NewCustomer | OnboardingKind::Minor => {}
            OnboardingKind::LinkCustomer | OnboardingKind::Upgrade => {
                return Err(Fault::invalid("kind"));
            }
            _ => return self.start_organisation(ctx, admitted, &request).await,
        }
        let principal = admitted.principal();
        match principal.channel() {
            Channel::App => {}
            // The number that the operator confirms does not come with the call.
            Channel::Ussd => return Err(GeneralError::FeatureDisabled.into()),
            _ => return Err(GeneralError::NotAllowed.into()),
        }
        let device = principal.device().ok_or(GeneralError::NotAllowed)?;
        let phone = request.phone.as_ref().ok_or(Fault::invalid("phone"))?;
        let phone = phone.reveal_for(&Within).clone();
        if !is_phone(&phone) {
            return Err(Fault::invalid("phone"));
        }
        let pack = self.pack().await?;
        let level = request.target_level.as_str().to_owned();
        if !pack.levels.contains(&level) {
            return Err(Fault::invalid("target_level"));
        }
        let acting = if request.kind == OnboardingKind::Minor {
            Some(self.guardian(admitted, &pack).await?.to_string())
        } else {
            None
        };
        let code = new_code(&*self.random, pack.settings.code_length);
        let beginning = Beginning {
            once: self.once(admitted, &request)?,
            kind: request.kind,
            acting,
            id: ApplicationId::new(&*self.clock, &*self.random),
            device: device.id.to_string(),
            pack,
            level,
            phone,
            code,
        };
        let (answer, send) = self.begin(ctx, &beginning).await??;
        if send {
            self.ports
                .send_code(&beginning.phone, &beginning.code)
                .await;
        }
        Ok(answer)
    }

    async fn begin(
        &self,
        ctx: &mut Context,
        beginning: &Beginning,
    ) -> Result<Result<(StartResponse, bool), OnboardingError>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.start",
            "begin 1",
            kit_flow::Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.Start"), |tx| {
            Box::pin(async move {
                if let Some(first) = self.first_answer(tx, &beginning.once).await? {
                    return Ok::<_, Fault>(Ok((first, false)));
                }
                if !self.count_codes(tx, beginning).await? {
                    // Nothing of the two counters stays when the code is not sent.
                    return Err(OnboardingError::CodeLimit.into());
                }
                let id = self.open_application(tx, beginning).await?;
                let hash = self.code_hash(id, &beginning.code)?;
                let lifetime = beginning.pack.settings.code_lifetime;
                let params = (row(id), &*beginning.device, &hash.as_bytes()[..], lifetime);
                tx.run::<PutCode>(params).await?;
                let now = tx.optional::<Moment>(()).await?;
                let now = now.ok_or(Fault::Damaged("moment"))?.0;
                let answer = StartResponse {
                    application_id: id,
                    next_step: crate::app::code("phone")?,
                    code_expires_at: Some(instant(now.saturating_add(lifetime))?),
                };
                self.keep_answer(tx, &beginning.once, &answer).await?;
                Ok(Ok((answer, true)))
            })
        })
        .await
    }

    pub(crate) fn code_hash(&self, id: ApplicationId, code: &str) -> Result<kit_db::Digest, Fault> {
        self.secrets
            .hash("code", &[&id.to_bytes(), code.as_bytes()])
    }

    /// One code more for the number and for the phone, unless either has had all (`ONB-011`).
    pub(crate) async fn count_codes_of(
        &self,
        tx: &mut Tx<'_>,
        pack: &Pack,
        phone: &str,
        device: &str,
    ) -> Result<bool, Fault> {
        let day = pack.today.to_string();
        let max = pack.settings.codes_per_day;
        for (label, value) in [("code-phone", phone), ("code-device", device)] {
            let key = self.secrets.hash(label, &[value.as_bytes()])?;
            let params = (&key.as_bytes()[..], &*day, "code", max);
            let counted = tx.optional::<CountAttempt>(params).await?;
            if !counted.is_some_and(|c| c.0) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn count_codes(&self, tx: &mut Tx<'_>, b: &Beginning) -> Result<bool, Fault> {
        self.count_codes_of(tx, &b.pack, &b.phone, &b.device).await
    }

    /// The open application of the number, or a new one (`ONB-006`).
    async fn open_application(
        &self,
        tx: &mut Tx<'_>,
        beginning: &Beginning,
    ) -> Result<ApplicationId, Fault> {
        let hash = self.secrets.hash("phone", &[beginning.phone.as_bytes()])?;
        let kind = beginning.kind.code();
        let found = tx
            .optional::<FindOpen>((&hash.as_bytes()[..], kind))
            .await?;
        if let Some((found,)) = found {
            let id = application_of(found)?;
            let app = lock_app(tx, id).await?.ok_or(Fault::Damaged("open"))?;
            if !app.has_run_out() {
                // Another guardian's application is not taken over.
                if app.acting != beginning.acting {
                    return Err(GeneralError::NotAllowed.into());
                }
                self.own_phone(tx, &app, &beginning.device, None).await?;
                return Ok(id);
            }
            self.expire(tx, app).await?;
        }
        let bound = format!("phone:{}", beginning.id);
        let sealed = self.secrets.seal(&bound, beginning.phone.as_bytes())?;
        let added = self
            .add(
                tx,
                &beginning.pack,
                NewApplication {
                    id: beginning.id,
                    kind: beginning.kind,
                    acting: beginning.acting.as_deref(),
                    party: None,
                    phone: Some((&sealed, &hash.as_bytes()[..], masked(&beginning.phone))),
                    device: None,
                    level: &beginning.level,
                    channel: "app",
                },
            )
            .await?;
        if added {
            return Ok(beginning.id);
        }
        // Another request made it in the meantime.
        let found = tx
            .optional::<FindOpen>((&hash.as_bytes()[..], kind))
            .await?;
        application_of(found.ok_or(GeneralError::ChangedMeanwhile)?.0)
    }

    pub(crate) async fn add(
        &self,
        tx: &mut Tx<'_>,
        pack: &Pack,
        new: NewApplication<'_>,
    ) -> Result<bool, Fault> {
        let kind = crate::ports::kind_word(new.kind);
        let today = pack.today.to_string();
        let params = (&*pack.country, &*kind, new.level, &*today);
        let journey = tx.optional::<CurrentJourney>(params).await?;
        let (journey, version, _) = journey.ok_or(GeneralError::NotFound)?;
        let phone = new.phone.as_ref();
        let params = (
            row(new.id),
            new.kind.code(),
            new.party,
            phone.map(|p| p.0),
            phone.map(|p| p.1),
            phone.map(|p| p.2.as_str()),
            new.device,
            &*pack.country,
            new.level,
            &*journey,
            version,
            new.channel,
            pack.settings.application_lifetime,
            new.acting,
        );
        if tx.optional::<AddApplication>(params).await?.is_none() {
            return Ok(false);
        }
        let none: Option<&[u8]> = None;
        let params = (row(new.id), "phone", "open", none, 0);
        tx.run::<PutStep>(params).await?;
        let app = lock_app(tx, new.id).await?.ok_or(Fault::Damaged("new"))?;
        tell::started(tx, &app).await?;
        Ok(true)
    }

    pub(crate) async fn upgrade(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StartUpgrade>,
        request: StartUpgradeRequest,
    ) -> Result<StartUpgradeResponse, Fault> {
        let once = self.once(admitted, &request)?;
        if let Some(first) = self.first_answer(tx, &once).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let party = principal.party().ok_or(GeneralError::NotAuthenticated)?;
        let pack = self.pack().await?;
        let level = request.target_level.as_str();
        let have = self.ports.level_of(party).await;
        let have = have.ok_or(Fault::unanswered())?;
        if !higher(&pack.levels, &have, level) {
            return Err(Fault::invalid("target_level"));
        }
        let holder = party.to_string();
        // A level taken for a missed review does not come back through an upgrade.
        let review = tx.optional::<OpenReview>((&*holder,)).await?;
        if review.is_some_and(|review| review.1 == "overdue") {
            return Err(GeneralError::NotAllowed.into());
        }
        // Adult services are not given to a minor (`ONB-062`).
        let today = pack.today.to_string();
        let minor = tx.optional::<StillMinor>((&*holder, &today)).await?;
        if minor.is_some() {
            return Err(GeneralError::NotAllowed.into());
        }
        let kind = OnboardingKind::Upgrade;
        let open = tx
            .optional::<FindPartyOpen>((&*holder, kind.code()))
            .await?;
        let id = if let Some((found,)) = open {
            application_of(found)?
        } else {
            self.begin_upgrade(tx, admitted, &pack, &holder, level)
                .await?
        };
        let mut app = lock_app(tx, id).await?.ok_or(Fault::Damaged("upgrade"))?;
        let journey = with_added(stored_journey(tx, &app).await?, &pack.added(&app))?;
        if app.state == OnboardingState::Started {
            app.state = OnboardingState::Collecting;
            app.save(tx).await?;
            if crate::app::all_given(&journey, &steps(tx, id).await?) {
                app.state = OnboardingState::Checking;
                app.save(tx).await?;
            }
            app = lock_app(tx, id).await?.ok_or(Fault::Damaged("upgrade"))?;
        }
        let answer = StartUpgradeResponse {
            application: view(&app, &journey, &steps(tx, id).await?, false)?,
        };
        self.keep_answer(tx, &once, &answer).await?;
        Ok(answer)
    }

    async fn begin_upgrade(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StartUpgrade>,
        pack: &Pack,
        holder: &str,
        level: &str,
    ) -> Result<ApplicationId, Fault> {
        let id = ApplicationId::new(&*self.clock, &*self.random);
        let device = admitted.principal().device().map(|d| d.id.to_string());
        let new = NewApplication {
            id,
            kind: OnboardingKind::Upgrade,
            acting: None,
            party: Some(holder),
            phone: None,
            device: device.as_deref(),
            level,
            channel: "app",
        };
        if !self.add(tx, pack, new).await? {
            return Err(GeneralError::ChangedMeanwhile.into());
        }
        self.carry_over(tx, id, holder).await?;
        Ok(id)
    }

    /// Steps of completed applications that are still valid are not asked again (`ONB-004`).
    async fn carry_over(
        &self,
        tx: &mut Tx<'_>,
        id: ApplicationId,
        party: &str,
    ) -> Result<(), Fault> {
        tx.run::<CopySteps>((row(id), party)).await?;
        let none: Option<&[u8]> = None;
        let lifetime = self.pack().await?.settings.application_lifetime;
        let params = (row(id), "phone", "done", none, lifetime);
        tx.run::<PutStep>(params).await?;
        Ok(())
    }

    pub(crate) async fn expire(&self, tx: &mut Tx<'_>, mut app: App) -> Result<(), Fault> {
        let done = steps(tx, app.id).await?;
        let last = done
            .iter()
            .filter(|s| s.status == "done")
            .max_by_key(|s| s.done_at);
        app.state = OnboardingState::Expired;
        app.save(tx).await?;
        tell::expired(tx, &app, last.map(|s| s.code.as_str())).await
    }

    pub(crate) async fn cancel(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CancelApplication>,
        request: CancelApplicationRequest,
    ) -> Result<CancelApplicationResponse, Fault> {
        let once = self.once(admitted, &request)?;
        if let Some(first) = self.first_answer(tx, &once).await? {
            return Ok(first);
        }
        let found = lock_app(tx, request.application_id).await?;
        let mut app = found
            .filter(|app| owns(app, admitted))
            .ok_or(GeneralError::NotFound)?;
        if app.is_final() || app.has_run_out() {
            return Err(OnboardingError::ApplicationEnded.into());
        }
        if request.etag.as_str() != app.version.to_string() {
            return Err(GeneralError::ChangedMeanwhile.into());
        }
        if !matches!(
            app.state,
            OnboardingState::Started | OnboardingState::Collecting
        ) {
            return Err(GeneralError::NotAllowed.into());
        }
        app.state = OnboardingState::Abandoned;
        app.save(tx).await?;
        let app = lock_app(tx, app.id).await?.ok_or(Fault::Damaged("gone"))?;
        let journey = stored_journey(tx, &app).await?;
        let answer = CancelApplicationResponse {
            application: view(&app, &journey, &steps(tx, app.id).await?, false)?,
        };
        self.keep_answer(tx, &once, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn resumed(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Resume>,
        request: ResumeRequest,
    ) -> Result<ResumeResponse, Fault> {
        let caller = admitted.principal().caller();
        let found = self.whole(ctx, request.application_id).await?;
        let (app, journey, steps) = found
            .filter(|(app, ..)| owns(app, admitted))
            .ok_or(GeneralError::NotFound)?;
        debug_assert!(OnboardingChannel::of(&app.channel).is_some());
        Ok(ResumeResponse {
            application: match caller {
                Caller::Customer => view(&app, &journey, &steps, false)?,
                _ => state_only(view(&app, &journey, &steps, false)?, &journey, &steps),
            },
        })
    }
}

/// What a new row of an application holds.
pub(crate) struct NewApplication<'a> {
    pub(crate) id: ApplicationId,
    pub(crate) kind: OnboardingKind,
    pub(crate) acting: Option<&'a str>,
    pub(crate) party: Option<&'a str>,
    /// Sealed number, keyed hash and masked form.
    pub(crate) phone: Option<(&'a [u8], &'a [u8], String)>,
    pub(crate) device: Option<&'a str>,
    pub(crate) level: &'a str,
    pub(crate) channel: &'a str,
}
