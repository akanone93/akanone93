// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Codes by message (identity.md §4.6): the SIM is asked first, numbers have limits, and the
//! answer is the same for every number.

use core::time::Duration;
use kit_flow::{Boundary, Moment};

use kit_contract::{Admitted, Halt, PersonalText};
use kit_db::{At, Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_ids::SessionId;

use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::once::still_running;
use crate::queries::SameCode;
use crate::queries::{AddCode, AddProof, CountAttempt, FindSession, LockCode, LockSession};
use crate::queries::{TryCode, VoidCode};
use crate::secrets::same;
use crate::session::{Asking, Need};
use crate::{IdentityCodePurpose, IdentityError, SendCodeRequest, SendCodeResponse, op};
use kit_db::RowId;

/// The only purpose whose codes are built.
const SIGN_IN: &str = "sign_in";
const NEW_NUMBER: &str = "phone_change";

struct Number;

impl kit_class::Purpose for Number {
    fn name(&self) -> &'static str {
        "identity.sign_in"
    }
}

/// The end of the code that this same request has stored before, so that it is not made a
/// second one. One that no longer counts is not sent again.
async fn sent_before(
    tx: &mut Tx<'_>,
    (session, purpose): (RowId, &str),
    hash: &[u8],
) -> Result<Option<At>, Fault> {
    match tx.optional::<SameCode>((session, purpose, hash)).await? {
        Some((until, true)) => Ok(Some(until)),
        Some(_) => Err(still_running()),
        None => Ok(None),
    }
}

pub(crate) fn digits(phone: &PersonalText) -> &str {
    phone.reveal_for(&Number)
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.SendCode`. Built for the purpose `sign_in`.
    ///
    /// # Errors
    /// `WLT-1362` when the SIM forbids a code, `WLT-0009` beyond the limit of the number,
    /// `WLT-1365` for a sign-in that takes no code.
    pub async fn send_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SendCode>,
        request: SendCodeRequest,
    ) -> Result<SendCodeResponse, Halt<IdentityError>> {
        if request.purpose == IdentityCodePurpose::PhoneChange {
            // A code to a new number is bound to the person who is signed in (`IDN-076`).
            let asking = Asking::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
            let intention = self.intention(admitted, &request);
            let intention = intention.map_err(|fault| fault.halt(asking.session))?;
            let code = intention.code(&self.secrets);
            let done = self.code_for_new(ctx, &asking, &request, code).await;
            return done.map_err(|fault| fault.halt(asking.session));
        }
        let session = request
            .session_id
            .ok_or(Fault::invalid("session_id"))
            .map_err(|fault| Halt::from(fault.refusal()))?;
        let sms = crate::factors::permits(self.settings.factors_forbidden, "sms_code");
        if request.purpose != IdentityCodePurpose::SignIn || !sms {
            return Err(IdentityError::ProofInvalid.into());
        }
        let intention = self.intention(admitted, &request);
        let intention = intention.map_err(|fault| fault.halt(session))?;
        self.code_for(ctx, session, intention.code(&self.secrets))
            .await
            .map_err(|fault| fault.halt(session))
    }

    /// A code to the new number of the person, bound to this session and this number.
    async fn code_for_new(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        request: &SendCodeRequest,
        code: String,
    ) -> Result<SendCodeResponse, Fault> {
        if request.session_id.is_some_and(|own| own != asking.session) {
            return Err(Fault::General(GeneralError::NotFound));
        }
        let phone = request.new_phone.as_ref();
        let phone = phone.ok_or(Fault::invalid("new_phone"))?;
        self.standing(ctx, asking, (Need::Use, "identity.SendCode"))
            .await?;
        let pace = self
            .secrets
            .hash("change-pace", &[&asking.party.to_bytes()]);
        self.count(ctx, "address", &pace, self.settings.phone_attempts)
            .await?;
        let number = self.secrets.hash("number", &[digits(phone).as_bytes()]);
        self.count(ctx, "number", &number, self.settings.number_attempts)
            .await?;
        let of = (Some(asking.party), asking.session);
        self.sim_noted(ctx, phone, of).await?;
        let id = row(asking.session.to_bytes());
        let hash = self.secrets.hash("code", &[id.as_bytes(), code.as_bytes()]);
        let tries = i16::from(self.settings.code_tries);
        let seconds = i32::try_from(self.settings.code_seconds).unwrap_or(0);
        self.boundaries.step_boundary(Boundary::new(
            "identity.codes",
            "code_for_new 1",
            Moment::BeforeChange,
        ));
        let At(expires_at) = ctx
            .transaction_boxed(Cause::operation("identity.SendCode"), |tx| {
                Box::pin(async move {
                    tx.lock::<LockSession>(&[id]).await?;
                    if let Some(until) = sent_before(tx, (id, NEW_NUMBER), &hash).await? {
                        return Ok(until);
                    }
                    tx.run::<VoidCode>((id, NEW_NUMBER)).await?;
                    let values = (id, NEW_NUMBER, &number[..], &hash[..], tries, seconds);
                    let added = tx.optional::<AddCode>(values).await?;
                    let stopped = Fault::General(GeneralError::StoppedForSafety);
                    Ok::<_, Fault>(added.ok_or(stopped)?.0)
                })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "identity.codes",
            "code_for_new 2",
            Moment::BeforeSending,
        ));
        self.outside
            .send_code(phone, &code, IdentityCodePurpose::PhoneChange)
            .await
            .ok_or_else(unanswered)?;
        Ok(SendCodeResponse { expires_at })
    }

    async fn code_for(
        &self,
        ctx: &mut Context,
        session: SessionId,
        code: String,
    ) -> Result<SendCodeResponse, Fault> {
        let phone = self.number_of(ctx, session).await?;
        let number = self.secrets.hash("number", &[digits(&phone).as_bytes()]);
        self.count(ctx, "number", &number, self.settings.number_attempts)
            .await?;
        self.sim_noted(ctx, &phone, (None, session)).await?;
        let id = row(session.to_bytes());
        let hash = self.secrets.hash("code", &[id.as_bytes(), code.as_bytes()]);
        let tries = i16::from(self.settings.code_tries);
        let seconds = i32::try_from(self.settings.code_seconds).unwrap_or(0);
        self.boundaries.step_boundary(Boundary::new(
            "identity.codes",
            "code_for 1",
            Moment::BeforeChange,
        ));
        let expires = ctx
            .transaction_boxed(Cause::operation("identity.SendCode"), |tx| {
                Box::pin(async move {
                    let found = tx.lock::<LockSession>(&[id]).await?;
                    if !matches!(found.first(), Some((state, true)) if state == "starting") {
                        return Err(Fault::Refused(IdentityError::ProofInvalid));
                    }
                    if let Some(until) = sent_before(tx, (id, SIGN_IN), &hash).await? {
                        return Ok(until);
                    }
                    tx.run::<VoidCode>((id, SIGN_IN)).await?;
                    let values = (id, SIGN_IN, &number[..], &hash[..], tries, seconds);
                    let added = tx.optional::<AddCode>(values).await?;
                    Ok(added
                        .ok_or(Fault::General(GeneralError::StoppedForSafety))?
                        .0)
                })
            })
            .await?;
        let At(expires_at) = expires;
        self.boundaries.step_boundary(Boundary::new(
            "identity.codes",
            "code_for 2",
            Moment::BeforeSending,
        ));
        self.outside
            .send_code(&phone, &code, IdentityCodePurpose::SignIn)
            .await
            .ok_or_else(unanswered)?;
        Ok(SendCodeResponse { expires_at })
    }

    /// Counts a try of a code and, if it is right, stores the proof `number`. Every entry
    /// counts, also a right one, and the count stays when the answer is a refusal.
    pub(crate) async fn enter_code(
        &self,
        ctx: &mut Context,
        session: SessionId,
        code: &str,
    ) -> Result<(), Fault> {
        let phone = self.number_of(ctx, session).await?;
        self.sim_noted(ctx, &phone, (None, session)).await?;
        let id = row(session.to_bytes());
        let hash = self.secrets.hash("code", &[id.as_bytes(), code.as_bytes()]);
        let proof = self
            .secrets
            .hash("proof", &[b"number", id.as_bytes(), &hash]);
        self.boundaries.step_boundary(Boundary::new(
            "identity.codes",
            "enter_code 1",
            Moment::BeforeChange,
        ));
        let right = ctx
            .transaction_boxed(Cause::operation("identity.AddProof"), |tx| {
                Box::pin(async move {
                    let found = tx.lock::<LockSession>(&[id]).await?;
                    if !matches!(found.first(), Some((state, true)) if state == "starting") {
                        return Ok::<_, Fault>(false);
                    }
                    let codes = tx.lock::<LockCode>(&[id]).await?;
                    let Some((code_id, _, stored, true)) =
                        codes.iter().find(|(_, purpose, ..)| purpose == SIGN_IN)
                    else {
                        return Ok(false);
                    };
                    let right = same(stored, &hash);
                    tx.run::<TryCode>((*code_id, right)).await?;
                    if right {
                        tx.optional::<AddProof>((&proof[..], id, "number")).await?;
                    }
                    Ok(right)
                })
            })
            .await?;
        if right {
            Ok(())
        } else {
            Err(IdentityError::SmsCodeWrong.into())
        }
    }

    /// The number of a sign-in that still runs. A sign-in on a known phone has none.
    pub(crate) async fn number_of(
        &self,
        ctx: &mut Context,
        session: SessionId,
    ) -> Result<PersonalText, Fault> {
        let id = row(session.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { rx.optional::<FindSession>((id,)).await.map_err(Fault::from) },
                )
            })
            .await?;
        let sealed = match found {
            Some((state, _, _, _, Some(sealed), _, true)) if state == "starting" => sealed,
            _ => return Err(IdentityError::ProofInvalid.into()),
        };
        self.secrets
            .open(session.to_bytes(), &sealed)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .map(PersonalText::new)
            .ok_or(Fault::General(GeneralError::StoppedForSafety))
    }

    /// Counts an attempt and commits the count, so that a refusal does not take it back.
    pub(crate) async fn count(
        &self,
        ctx: &mut Context,
        kind: &'static str,
        key: &[u8; 32],
        limit: i32,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "identity.codes",
            "count 1",
            Moment::BeforeChange,
        ));
        let count = ctx
            .transaction_boxed(Cause::operation("identity.SendCode"), |tx| {
                Box::pin(async move {
                    let row = tx.optional::<CountAttempt>((kind, &key[..])).await?;
                    Ok::<_, Fault>(row.map_or(i32::MAX, |(count,)| count))
                })
            })
            .await?;
        within(count, limit)
    }

    /// `sim_status`: no code after a change of SIM, and none without an answer. The signal
    /// that says why, if the number is refused.
    pub(crate) async fn sim_fault(&self, phone: &PersonalText) -> Option<&'static str> {
        let Some(sim) = self.outside.sim(phone).await else {
            return self
                .settings
                .sim_answer_needed
                .then_some("sim_check_missing");
        };
        let window = i64::try_from(self.settings.sim_change_window.as_millis()).unwrap_or(i64::MAX);
        let recent = sim.changed_at.is_some_and(|at| {
            self.clock
                .now()
                .unix_millis()
                .saturating_sub(at.unix_millis())
                < window
        });
        recent.then_some("sim_changed")
    }
}

pub(crate) fn within(count: i32, limit: i32) -> Result<(), Fault> {
    if count <= limit {
        Ok(())
    } else {
        Err(GeneralError::TooManyRequests {
            after: Duration::from_hours(1),
        }
        .into())
    }
}
