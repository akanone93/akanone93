// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Codes by message (identity.md §4.6): the SIM is asked first, numbers have limits, and the
//! answer is the same for every number.

use core::time::Duration;
use kit_flow::{Boundary, Moment};

use kit_contract::{Admitted, Halt, PersonalText};
use kit_db::{At, Cause, Context};
use kit_errors::GeneralError;
use kit_ids::SessionId;

use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::queries::{AddCode, AddProof, CountAttempt, FindSession, LockCode, LockSession};
use crate::queries::{TryCode, VoidCode};
use crate::secrets::{new_code, same};
use crate::{IdentityCodePurpose, IdentityError, SendCodeRequest, SendCodeResponse, op};

/// The only purpose whose codes are built.
const SIGN_IN: &str = "sign_in";

struct Number;

impl kit_class::Purpose for Number {
    fn name(&self) -> &'static str {
        "identity.sign_in"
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
        _admitted: &Admitted<op::SendCode>,
        request: SendCodeRequest,
    ) -> Result<SendCodeResponse, Halt<IdentityError>> {
        // The operation is public and so carries no session: a code to a new number has no
        // one it could be bound to.
        if request.purpose == IdentityCodePurpose::PhoneChange {
            return Err(GeneralError::ApprovalRequired.into());
        }
        let session = request
            .session_id
            .ok_or(Fault::invalid("session_id"))
            .map_err(|fault| Halt::from(fault.refusal()))?;
        if request.purpose != IdentityCodePurpose::SignIn {
            return Err(IdentityError::ProofInvalid.into());
        }
        self.code_for(ctx, session)
            .await
            .map_err(|fault| fault.halt(session))
    }

    async fn code_for(
        &self,
        ctx: &mut Context,
        session: SessionId,
    ) -> Result<SendCodeResponse, Fault> {
        let phone = self.number_of(ctx, session).await?;
        let number = self.secrets.hash("number", &[digits(&phone).as_bytes()]);
        self.count(ctx, "number", &number, self.settings.number_attempts)
            .await?;
        self.sim_noted(ctx, &phone, (None, session)).await?;
        let code = new_code(&*self.random);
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
        self.outside
            .send_code(&phone, &code)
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
