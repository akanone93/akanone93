// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The change of the phone number: `approve+`, a code to the new number whose SIM passed the
//! check, not during a cooling-off and not more often than the country pack allows
//! (`IDN-075`, `IDN-076`).

use kit_contract::{Admitted, Halt, PersonalText, Principal, Strength, Token};
use kit_db::{At, Cause, Context, RowId};
use kit_errors::GeneralError;

use crate::codes::digits;
use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::queries::{AddCode, LockPhoneCode, LockSession, NotePhoneChange, TryCode, VoidCode};
use crate::secrets::{new_code, same};
use crate::session::{Asking, Need};
use crate::{ChangePhoneRequest, ChangePhoneResponse, IdentityError, SendCodeResponse, op};

const PURPOSE: &str = "phone_change";

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.SendCode` for a new number, from a session.
    pub(crate) async fn phone_code(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        phone: Option<PersonalText>,
    ) -> Result<SendCodeResponse, Fault> {
        let asking = Asking::of(principal)?;
        let phone = phone.ok_or(Fault::invalid("new_phone"))?;
        self.standing(ctx, &asking, (Need::Use, "identity.SendCode"))
            .await?;
        self.open_access(ctx, asking.party).await?;
        self.not_cooling(ctx, asking.party).await?;
        let number = self.secrets.hash("number", &[digits(&phone).as_bytes()]);
        let limit = self.settings.number_attempts;
        self.count(ctx, "number", &number, limit).await?;
        self.sim_allows(&phone).await?;
        let code = new_code(&*self.random);
        let id = row(asking.session.to_bytes());
        let hash = self.secrets.hash("code", &[id.as_bytes(), code.as_bytes()]);
        let tries = i16::from(self.settings.code_tries);
        let seconds = i32::try_from(self.settings.code_seconds).unwrap_or(0);
        let At(expires_at) = ctx
            .transaction_boxed(Cause::operation("identity.SendCode"), |tx| {
                Box::pin(async move {
                    tx.lock::<LockSession>(&[id]).await?;
                    tx.run::<VoidCode>((id, PURPOSE)).await?;
                    let values = (id, PURPOSE, &number[..], &hash[..], tries, seconds);
                    let added = tx.optional::<AddCode>(values).await?;
                    Ok::<_, Fault>(added.ok_or_else(Fault::damaged)?.0)
                })
            })
            .await?;
        let sent = self.outside.send_code(&phone, &code).await;
        sent.ok_or_else(unanswered)?;
        Ok(SendCodeResponse { expires_at })
    }

    /// `identity.ChangePhone`.
    ///
    /// # Errors
    /// `WLT-1395` during a cooling-off, `WLT-1397` beyond the limit of the country pack,
    /// `WLT-1362` or `WLT-1363` for the code and the SIM, and those of the own session.
    pub async fn change_phone(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ChangePhone>,
        request: ChangePhoneRequest,
    ) -> Result<ChangePhoneResponse, Halt<IdentityError>> {
        let plus = admitted.evidence().approval();
        if plus.is_none_or(|approval| approval.strength() != Strength::ApprovePlus) {
            return Err(GeneralError::ApprovalRequired.into());
        }
        let key = admitted
            .key()
            .ok_or(GeneralError::InvalidRequest { field: "key" })?;
        let asking = Asking::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let done = self.renumber(ctx, &asking, key.as_str(), &request).await;
        done.map_err(|fault| fault.halt(asking.session))
    }

    async fn renumber(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        key: &str,
        request: &ChangePhoneRequest,
    ) -> Result<ChangePhoneResponse, Fault> {
        let operation = "identity.ChangePhone";
        self.standing(ctx, asking, (Need::Use, operation)).await?;
        let phone = &request.new_phone;
        self.sim_allows(phone).await?;
        let number = self.secrets.hash("number", &[digits(phone).as_bytes()]);
        let action = self.secrets.hash("change", &[key.as_bytes()]);
        let action = action
            .first_chunk::<16>()
            .copied()
            .ok_or_else(Fault::damaged)?;
        let action = RowId::new(action);
        let right = self
            .code_entered(ctx, asking, &request.sms_code, &number)
            .await?;
        let word = self
            .note_change(ctx, asking, (action, number, right))
            .await?;
        match word.as_str() {
            // A repeat has its code used up already; a first request needs a right one.
            "repeat" | "noted" => {}
            "unproven" => return Err(IdentityError::SmsCodeWrong.into()),
            "cooling" => {
                self.not_cooling(ctx, asking.party).await?;
                return Err(Fault::damaged());
            }
            "limit" => return Err(IdentityError::PhoneChangeLimit.into()),
            "blocked" => return Err(IdentityError::AccessBlocked.into()),
            _ => return Err(GeneralError::KeyReused.into()),
        }
        let at = self.outside.change_phone(asking.party, phone, key).await;
        Ok(ChangePhoneResponse {
            takes_effect_at: at.ok_or_else(unanswered)?,
        })
    }

    /// One try of the code for this new number.
    async fn code_entered(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        code: &Token,
        number: &[u8; 32],
    ) -> Result<bool, Fault> {
        let id = row(asking.session.to_bytes());
        let hash = self
            .secrets
            .hash("code", &[id.as_bytes(), code.as_str().as_bytes()]);
        ctx.transaction_boxed(Cause::operation("identity.ChangePhone"), |tx| {
            Box::pin(async move {
                tx.lock::<LockSession>(&[id]).await?;
                let open = tx.lock::<LockPhoneCode>(&[id]).await?;
                let Some((code, stored, of, true)) = open.first() else {
                    return Ok::<_, Fault>(false);
                };
                if !same(of, number) {
                    return Ok(false);
                }
                let right = same(stored, &hash);
                tx.run::<TryCode>((*code, right)).await?;
                Ok(right)
            })
        })
        .await
    }

    /// Counts and notes the change, so that one that is handed over is never lost.
    async fn note_change(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        (action, number, proven): (RowId, [u8; 32], bool),
    ) -> Result<String, Fault> {
        let person = row(asking.party.to_bytes());
        let most = i32::from(self.settings.phone_changes);
        ctx.transaction_boxed(Cause::operation("identity.ChangePhone"), |tx| {
            Box::pin(async move {
                let values = (person, action, &number[..], most, proven);
                let word = tx.optional::<NotePhoneChange>(values).await?;
                Ok::<_, Fault>(word.ok_or_else(Fault::damaged)?.0)
            })
        })
        .await
    }
}
