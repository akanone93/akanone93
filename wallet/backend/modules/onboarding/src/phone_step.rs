// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The phone step: a code is sent, and its proof binds the phone to the application.

use kit_contract::{Admitted, Token};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::ApplicationId;

use crate::app::{App, lock_app, row};
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::once::Once;
use crate::ports::{Pack, Ports};
use crate::queries::UseCode;
use crate::rules::in_hex;
use crate::submit::{ended, open};
use crate::views::etag;
use crate::{
    OnboardingError, OnboardingState, OnboardingStepData, OnboardingStepStatus, SubmitStepResponse,
    Within, op,
};

impl<P: Ports> OnboardingModule<P> {
    /// The number is proven by the code; the phone that proves it takes over (`ONB-005`).
    /// The token stands in the first answer alone: no secret is stored.
    pub(crate) async fn phone_step(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitStep>,
        pack: &Pack,
        once: &Once,
        id: ApplicationId,
        data: Option<&OnboardingStepData>,
    ) -> Result<SubmitStepResponse, Fault> {
        let device = admitted.principal().device();
        let device = device.ok_or(GeneralError::NotAllowed)?.id.to_string();
        match data {
            Some(OnboardingStepData::PhoneCode(code)) => {
                let hash = self.code_hash(id, code.code.as_str())?;
                let mut bytes = [0_u8; 32];
                self.random.fill(&mut bytes);
                let token = in_hex(&bytes);
                let proof = Proof {
                    id,
                    device: &device,
                    code: hash,
                    token: self.secrets.hash("token", &[token.as_bytes()])?,
                };
                let token = Token::parse(&token).map_err(|_| Fault::Damaged("token"))?;
                let (mut answer, new) = self.prove(ctx, pack, once, &proof).await??;
                answer.application_token = new.then_some(token);
                Ok(answer)
            }
            Some(OnboardingStepData::Phone(phone)) => {
                let phone = phone.phone.reveal_for(&Within).clone();
                self.resend(ctx, pack, once, id, &phone, &device).await
            }
            _ => Err(Fault::invalid("data")),
        }
    }

    /// The answer, and whether this request is the one that proved the number.
    async fn prove(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        once: &Once,
        proof: &Proof<'_>,
    ) -> Result<Result<(SubmitStepResponse, bool), OnboardingError>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.phone_step",
            "prove 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
            Box::pin(async move {
                if let Some(first) = self.first_answer(tx, once).await? {
                    return Ok::<_, Fault>(Ok((first, false)));
                }
                let app = lock_app(tx, proof.id).await?;
                let app = app.ok_or(GeneralError::NotFound)?;
                let params = (
                    row(proof.id),
                    proof.device,
                    &proof.code.as_bytes()[..],
                    pack.settings.code_tries,
                );
                let word = tx.optional::<UseCode>(params).await?;
                match word.ok_or(Fault::Damaged("code"))?.0.as_str() {
                    "ok" => {}
                    // The try is counted, so this transaction is kept.
                    "wrong" => return Ok(Err(OnboardingError::CodeInvalid)),
                    _ => return Err(GeneralError::NotFound.into()),
                }
                ended(&app)?;
                self.bind(tx, pack, app, proof).await?;
                let answer = self.composed(tx, pack, proof.id, "phone").await?;
                self.keep_answer(tx, once, &answer).await?;
                Ok(Ok((answer, true)))
            })
        })
        .await
    }

    async fn bind(
        &self,
        tx: &mut Tx<'_>,
        pack: &Pack,
        mut app: App,
        proof: &Proof<'_>,
    ) -> Result<(), Fault> {
        self.own_phone(tx, &app, proof.device, None).await?;
        app.device = Some(proof.device.to_owned());
        app.token = Some(proof.token.as_bytes().to_vec());
        let first = app.state == OnboardingState::Started;
        if first {
            app.state = OnboardingState::Collecting;
        }
        app.save(tx).await?;
        if first {
            let app = lock_app(tx, proof.id).await?;
            let open = open(tx, pack, app.ok_or(Fault::Damaged("gone"))?).await?;
            self.finish_step(tx, pack, open, "phone", None).await?;
        }
        Ok(())
    }

    async fn resend(
        &self,
        ctx: &mut Context,
        pack: &Pack,
        once: &Once,
        id: ApplicationId,
        phone: &str,
        device: &str,
    ) -> Result<SubmitStepResponse, Fault> {
        let code = crate::rules::new_code(&*self.random, pack.settings.code_length);
        let hash = self.secrets.hash("phone", &[phone.as_bytes()])?;
        let code_hash = self.code_hash(id, &code)?;
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.phone_step",
            "resend 1",
            Moment::BeforeChange,
        ));
        let (answer, send) = ctx
            .transaction_boxed(Cause::operation("onboarding.SubmitStep"), |tx| {
                Box::pin(async move {
                    if let Some(first) = self.first_answer(tx, once).await? {
                        return Ok::<_, Fault>((first, false));
                    }
                    let app = lock_app(tx, id).await?;
                    let app = app
                        .filter(|a| a.phone_hash.as_deref() == Some(&hash.as_bytes()[..]))
                        .ok_or(GeneralError::NotFound)?;
                    ended(&app)?;
                    self.own_phone(tx, &app, device, None).await?;
                    if !self.count_codes_of(tx, pack, phone, device).await? {
                        return Err(OnboardingError::CodeLimit.into());
                    }
                    let lifetime = pack.settings.code_lifetime;
                    let params = (row(id), device, &code_hash.as_bytes()[..], lifetime);
                    tx.run::<crate::queries::PutCode>(params).await?;
                    let answer = code_sent()?;
                    self.keep_answer(tx, once, &answer).await?;
                    Ok((answer, true))
                })
            })
            .await?;
        if send {
            self.ports.send_code(phone, &code).await;
        }
        Ok(answer)
    }
}

/// The same answer for every number that was sent a code again (`ONB-013`).
fn code_sent() -> Result<SubmitStepResponse, Fault> {
    Ok(SubmitStepResponse {
        state: OnboardingState::Started,
        step_status: OnboardingStepStatus::Open,
        next_step: Some(crate::app::code("phone")?),
        application_token: None,
        etag: etag(1)?,
    })
}

struct Proof<'a> {
    id: ApplicationId,
    device: &'a str,
    code: kit_db::Digest,
    token: kit_db::Digest,
}
