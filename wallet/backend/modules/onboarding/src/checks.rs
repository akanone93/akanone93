// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The identity checks: register, document and face. A call to a connector stands between two
//! transactions; nothing but a clear answer counts as passed.

use kit_contract::Value;
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApplicationId, VerificationId};

use crate::app::{App, lock_app, row, steps};
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::ports::{CheckAnswer, CheckRequest, Identity, Pack, Ports};
use crate::queries::{
    AddVerification, AskedVerification, CountAttempt, FindVerification, FinishVerification,
    LatestVerifications, ListDocuments, PassAttempt, PutStep,
};
use crate::rules::in_hex;
use crate::submit::{ended, open, to_take};
use crate::{OnboardingDocumentKind, OnboardingError, OnboardingState, OnboardingStepData, Within};

/// What became of the answer of a connector.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Settled {
    Taken,
    Unreadable,
    Waiting,
    /// Final before: the answer changes nothing (`ONB-029`).
    Ignored,
}

/// The identity as stored in the data of a step.
pub(crate) fn identity_json(identity: &Identity) -> String {
    serde_json::json!({
        "number": identity.number,
        "name": identity.name,
        "born": identity.date_of_birth,
    })
    .to_string()
}

pub(crate) fn identity_of(json: &str) -> Option<Identity> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |name: &str| v.get(name).and_then(Value::as_str).map(str::to_owned);
    Some(Identity {
        number: text("number")?,
        name: text("name").unwrap_or_default(),
        date_of_birth: text("born").unwrap_or_default(),
    })
}

/// Where the typed data differ from the register: field, typed value, register value.
fn differences(typed: &str, register: &Identity) -> Vec<Value> {
    let v: Value = serde_json::from_str(typed).unwrap_or_default();
    let name = v.pointer("/name/displayName").and_then(Value::as_str);
    let born = v.get("dateOfBirth").and_then(Value::as_str);
    [
        ("name", name, register.name.as_str()),
        ("dateOfBirth", born, register.date_of_birth.as_str()),
    ]
    .into_iter()
    .filter_map(|(field, typed, held)| {
        let typed = typed.filter(|typed| *typed != held)?;
        Some(serde_json::json!({"field": field, "typed": typed, "register": held}))
    })
    .collect()
}

impl<P: Ports> OnboardingModule<P> {
    pub(crate) async fn identity_step(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
        step: &str,
        data: &OnboardingStepData,
        captured_by: &'static str,
    ) -> Result<(), Fault> {
        if step != "register" && !self.ports.certified() {
            return Err(OnboardingError::CheckNotAvailable.into());
        }
        self.allowed_to_ask(ctx, id, step).await?;
        let claimed = match data {
            OnboardingStepData::Identity(x) if step == "register" => {
                let number = x.identity_number.reveal_for(&Within).clone();
                if number.is_empty() || number.len() > 64 {
                    return Err(Fault::invalid("identity_number"));
                }
                Some(Identity {
                    number,
                    name: String::new(),
                    date_of_birth: (x.date_of_birth.as_ref())
                        .map_or_else(String::new, |d| d.reveal_for(&Within).clone()),
                })
            }
            OnboardingStepData::File(part) if step != "register" => {
                let Some(file) = self.upload(ctx, pack, id, step, part).await? else {
                    return Ok(());
                };
                self.keep_document(ctx, id, step, file, captured_by).await?;
                None
            }
            _ => return Err(Fault::invalid("data")),
        };
        let Some(verification) = self.begin_check(ctx, pack, id, step, claimed).await? else {
            return Ok(());
        };
        if self.run_check(ctx, pack, id, verification, step).await? == Settled::Unreadable {
            return Err(OnboardingError::ImageNotUsable.into());
        }
        Ok(())
    }

    /// Records the call before it is made. Nothing where one is under way already.
    async fn begin_check(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
        step: &str,
        claimed: Option<Identity>,
    ) -> Result<Option<RowId>, Fault> {
        let sealed = claimed
            .as_ref()
            .map(|c| {
                let bound = format!("step:{id}:{step}");
                self.secrets.seal(&bound, identity_json(c).as_bytes())
            })
            .transpose()?;
        let number = claimed.map(|c| c.number);
        let verification = RowId::new(VerificationId::new(&*self.clock, &*self.random).to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.checks",
            "begin_check 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
            let (sealed, number) = (&sealed, &number);
            Box::pin(async move {
                let app = lock_app(tx, id).await?.ok_or(GeneralError::NotFound)?;
                ended(&app)?;
                let open = open(tx, pack, app).await?;
                if !to_take(&open, step)? {
                    return Ok::<_, Fault>(None);
                }
                let latest = tx.all::<LatestVerifications>((row(id),)).await?;
                if latest.iter().any(|v| v.1 == step && v.3 == "requested") {
                    return Ok(None);
                }
                self.count_check(tx, pack, &open.app, number.as_deref())
                    .await?;
                let params = (verification, row(id), step, step);
                if tx.optional::<AddVerification>(params).await?.is_none() {
                    return Ok(None);
                }
                let lifetime = pack.settings.application_lifetime;
                let params = (row(id), step, "waiting", sealed.as_deref(), lifetime);
                tx.run::<PutStep>(params).await?;
                Ok(Some(verification))
            })
        })
        .await
    }

    /// The keys of the daily counters of a check: phone, person and identity number.
    fn check_keys(&self, app: &App, number: Option<&str>) -> Result<Vec<Vec<u8>>, Fault> {
        let mut keys = Vec::new();
        keys.extend(app.phone_hash.clone());
        if let Some(party) = app.party {
            let hash = self
                .secrets
                .hash("party", &[party.to_string().as_bytes()])?;
            keys.push(hash.as_bytes().to_vec());
        }
        let identity = match number {
            Some(number) => Some(self.identity_hash(number)?),
            None => app.identity.clone(),
        };
        keys.extend(identity);
        Ok(keys)
    }

    pub(crate) fn identity_hash(&self, number: &str) -> Result<Vec<u8>, Fault> {
        let hash = self.secrets.hash("identity", &[number.as_bytes()])?;
        Ok(hash.as_bytes().to_vec())
    }

    /// Refuses before any connector is asked once a key has had its checks (`ONB-023`).
    async fn count_check(
        &self,
        tx: &mut Tx<'_>,
        pack: &Pack,
        app: &App,
        number: Option<&str>,
    ) -> Result<(), Fault> {
        let day = pack.today.to_string();
        for key in self.check_keys(app, number)? {
            let params = (&*key, &*day, "check", pack.settings.max_attempts);
            let counted = tx.optional::<CountAttempt>(params).await?;
            if !counted.is_some_and(|c| c.0) {
                return Err(OnboardingError::CheckLimit.into());
            }
        }
        Ok(())
    }

    /// Asks the connector for a recorded verification and takes its answer.
    pub(crate) async fn run_check(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
        verification: RowId,
        step: &str,
    ) -> Result<Settled, Fault> {
        let request = self.request_of(ctx, id, verification, step).await?;
        let answer = self.ports.check(request).await;
        self.settle(ctx, pack, id, verification, answer).await
    }

    async fn request_of(
        &self,
        ctx: &mut Context,
        id: ApplicationId,
        verification: RowId,
        step: &str,
    ) -> Result<CheckRequest, Fault> {
        let (stored, documents) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let stored = crate::app::read_steps(rx, id).await?;
                    let documents = rx.all::<ListDocuments>((row(id),)).await?;
                    Ok::<_, Fault>((stored, documents))
                })
            })
            .await?;
        // The number of the register goes with every check, so that a face or a document is
        // compared with the right person.
        let claimed = stored
            .iter()
            .find(|s| s.code == "register")
            .and_then(|s| s.data.as_deref())
            .map(|d| self.secrets.open_text(&format!("step:{id}:register"), d))
            .transpose()?
            .and_then(|json| identity_of(&json));
        let mut images = Vec::new();
        for (document, at, kind, _, reference) in documents {
            if at != step {
                continue;
            }
            let sealed = self.ports.get(&reference).await;
            let sealed = sealed.ok_or(Fault::unanswered())?;
            let bound = format!("document:{}", hex(document));
            let kind = OnboardingDocumentKind::of(&kind).ok_or(Fault::Damaged("kind"))?;
            images.retain(|(held, _)| *held != kind);
            images.push((kind, self.secrets.open(&bound, &sealed)?));
        }
        Ok(CheckRequest {
            reference: VerificationId::from_bytes(*verification.as_bytes())
                .map_err(|_| Fault::Damaged("verification"))?,
            kind: match step {
                "register" => "register",
                "document" => "document",
                _ => "face",
            },
            identity_number: claimed.as_ref().map(|c| c.number.clone()),
            date_of_birth: claimed.map(|c| c.date_of_birth),
            images,
        })
    }

    pub(crate) async fn settle(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        id: ApplicationId,
        verification: RowId,
        answer: CheckAnswer,
    ) -> Result<Settled, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.checks",
            "settle 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
            let answer = &answer;
            Box::pin(async move { self.take(tx, pack, id, verification, answer).await })
        })
        .await
    }

    async fn take(
        &self,
        tx: &mut Tx<'_>,
        pack: &Pack,
        id: ApplicationId,
        verification: RowId,
        answer: &CheckAnswer,
    ) -> Result<Settled, Fault> {
        let mut app = lock_app(tx, id).await?.ok_or(GeneralError::NotFound)?;
        let params = (verification, pack.settings.check_wait);
        let found = tx.optional::<FindVerification>(params).await?;
        let (owner, step, _, result, overdue) = found.ok_or(GeneralError::NotFound)?;
        let open_result = matches!(result.as_str(), "requested" | "not_available");
        let latest = tx.all::<LatestVerifications>((row(id),)).await?;
        let newest = latest.iter().any(|v| v.0 == verification);
        if owner != row(id) || !open_result || !newest || app.state != OnboardingState::Collecting {
            return Ok(Settled::Ignored);
        }
        let lifetime = pack.settings.application_lifetime;
        let none: Option<&[u8]> = None;
        let (word, status) = match answer {
            CheckAnswer::Unavailable if result == "requested" && overdue => {
                ("not_available", "failed")
            }
            CheckAnswer::Unavailable => {
                tx.run::<AskedVerification>((verification,)).await?;
                return Ok(Settled::Waiting);
            }
            CheckAnswer::Failed { unreadable } => {
                ("failed", if *unreadable { "open" } else { "failed" })
            }
            CheckAnswer::Unclear => {
                // The typed number counts for duplicates until staff have decided.
                let stored = steps(tx, id).await?;
                if app.identity.is_none()
                    && let Some(number) = self.claimed(id, &stored)?
                {
                    app.identity = Some(self.identity_hash(&number)?);
                }
                ("unclear", "done")
            }
            CheckAnswer::Passed(identity) => {
                return self
                    .pass(tx, pack, app, verification, &step, identity.as_ref())
                    .await;
            }
        };
        tx.run::<FinishVerification>((verification, word, None, none))
            .await?;
        if status == "done" {
            app.screening = None;
            app.save(tx).await?;
            let app = lock_app(tx, id).await?.ok_or(Fault::Damaged("gone"))?;
            let open = open(tx, pack, app).await?;
            self.finish_step(tx, pack, open, &step, None).await?;
        } else {
            tx.run::<PutStep>((row(id), &step, status, none, lifetime))
                .await?;
        }
        let unreadable = matches!(answer, CheckAnswer::Failed { unreadable: true });
        Ok(if unreadable {
            Settled::Unreadable
        } else {
            Settled::Taken
        })
    }

    fn claimed(
        &self,
        id: ApplicationId,
        stored: &[crate::app::Step],
    ) -> Result<Option<String>, Fault> {
        let register = stored.iter().find(|s| s.code == "register");
        let Some(sealed) = register.and_then(|s| s.data.as_deref()) else {
            return Ok(None);
        };
        let json = self
            .secrets
            .open_text(&format!("step:{id}:register"), sealed)?;
        Ok(identity_of(&json).map(|identity| identity.number))
    }

    /// A passed check: the register or the document decides who the applicant is
    /// (`ONB-021`); two sources that disagree are for staff.
    async fn pass(
        &self,
        tx: &mut Tx<'_>,
        pack: &Pack,
        mut app: App,
        verification: RowId,
        step: &str,
        identity: Option<&Identity>,
    ) -> Result<Settled, Fault> {
        let id = app.id;
        let stored = steps(tx, id).await?;
        let mut word = "passed";
        let mut data = None;
        let mut noted = None;
        if let Some(identity) = identity {
            let hash = self.identity_hash(&identity.number)?;
            if app.identity.as_ref().is_some_and(|held| *held != hash) {
                word = "unclear";
            } else {
                app.identity = Some(hash);
                let bound = format!("step:{id}:{step}");
                data = Some(
                    self.secrets
                        .seal(&bound, identity_json(identity).as_bytes())?,
                );
                noted = self.noted(id, &stored, identity)?;
            }
        } else if step != "face" {
            // A register or a document that names nobody proves nothing.
            word = "unclear";
        }
        let params = (verification, word, None, noted.as_deref());
        tx.run::<FinishVerification>(params).await?;
        if word == "passed" {
            let day = pack.today.to_string();
            for key in self.check_keys(&app, None)? {
                tx.run::<PassAttempt>((&*key, &*day, "check")).await?;
            }
        }
        app.save(tx).await?;
        let app = lock_app(tx, id).await?.ok_or(Fault::Damaged("gone"))?;
        let open = open(tx, pack, app).await?;
        self.finish_step(tx, pack, open, step, data.as_deref())
            .await?;
        Ok(Settled::Taken)
    }

    fn noted(
        &self,
        id: ApplicationId,
        stored: &[crate::app::Step],
        register: &Identity,
    ) -> Result<Option<Vec<u8>>, Fault> {
        let typed = stored.iter().find(|s| s.code == "personal_data");
        let Some(sealed) = typed.and_then(|s| s.data.as_deref()) else {
            return Ok(None);
        };
        let typed = self
            .secrets
            .open_text(&format!("step:{id}:personal_data"), sealed)?;
        let found = differences(&typed, register);
        if found.is_empty() {
            return Ok(None);
        }
        let written = Value::from(found).to_string();
        self.secrets
            .seal(&format!("differences:{id}"), written.as_bytes())
            .map(Some)
    }
}

pub(crate) fn hex(id: RowId) -> String {
    in_hex(id.as_bytes())
}
