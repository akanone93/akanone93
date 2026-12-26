// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Passkeys of the business portal (identity.md §2.8, `IDN-025`): adding with an approval,
//! removal, and the one-time number that a passkey signs.

use kit_contract::{Admitted, Halt, PersonalText, Token};
use kit_db::{At, Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, PartyId, SessionId};
use proofs::{PersonKey, Word};

use crate::module::{Fault, Outside, SignIn, Web, row};
use crate::once::Intention;
use crate::op;
use crate::queries::{AddChallenge, AddPasskeyRow, CountAttempt, EndPasskey, FindSession};
use crate::queries::{GuardianOf, ListPasskeys, LockAccess, PasskeyOfApproval};
use crate::queries::{PasskeyState, TakeChallenge};
use crate::secrets::{base64, url64};
use crate::session::{Asking, Need};
use crate::tell::tell;
use crate::{AddPasskeyRequest, AddPasskeyResponse, IdentityChallengeKind, IdentityError};
use crate::{GetChallengeRequest, GetChallengeResponse, IdentityPasskey};
use crate::{RemovePasskeyRequest, RemovePasskeyResponse};

const REFUSED: Fault = Fault::Refused(IdentityError::PasskeyInvalid);

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// The portal of the institution, while it takes passkeys.
    pub(crate) fn portal(&self) -> Result<&Web, Fault> {
        let web = self.trust.web.as_ref();
        web.filter(|_| self.settings.passkeys).ok_or(REFUSED)
    }

    /// `identity.GetChallenge` for a passkey: a one-time number for one sign-in or session.
    ///
    /// # Errors
    /// `WLT-1350` for a sign-in that there is not, `WLT-0009` beyond the limit of the session;
    /// another kind of number is refused.
    pub async fn get_challenge(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetChallenge>,
        request: GetChallengeRequest,
    ) -> Result<GetChallengeResponse, Halt<IdentityError>> {
        if request.kind != IdentityChallengeKind::Passkey
            || request.pin_purpose.is_some()
            || request.signed_hash.is_some()
        {
            return Err(GeneralError::InvalidRequest { field: "kind" }.into());
        }
        let Some(session) = request.session_id else {
            let field = "session_id";
            return Err(GeneralError::InvalidRequest { field }.into());
        };
        let intention = self.intention(admitted, &request);
        let intention = intention.map_err(|fault| fault.halt(session))?;
        let done = self.number(ctx, session, &intention).await;
        done.map_err(|fault| fault.halt(session))
    }

    async fn number(
        &self,
        ctx: &mut Context,
        session: SessionId,
        intention: &Intention,
    ) -> Result<GetChallengeResponse, Fault> {
        self.portal()?;
        let mut bytes = [0_u8; 32];
        self.random.fill(&mut bytes);
        let number = url64(&bytes).ok_or_else(Fault::damaged)?;
        let hash = self.secrets.hash("challenge", &[number.as_bytes()]);
        let id = row(session.to_bytes());
        let pace = self.secrets.hash("challenge-pace", &[id.as_bytes()]);
        let limit = self.settings.phone_attempts;
        let seconds = i32::try_from(self.settings.challenge_seconds).unwrap_or(0);
        self.boundaries.step_boundary(Boundary::new(
            "identity.passkey",
            "number 1",
            Moment::BeforeChange,
        ));
        let At(expires_at) = ctx
            .transaction_boxed(Cause::operation("identity.GetChallenge"), |tx| {
                Box::pin(async move {
                    let found = tx.optional::<FindSession>((id,)).await?;
                    let runs = found.is_some_and(|found| found.0 != "ended" && found.6);
                    if !runs {
                        return Err(IdentityError::SignInFailed.into());
                    }
                    let values = ("address", &pace[..]);
                    let counted = tx.optional::<CountAttempt>(values).await?;
                    crate::codes::within(counted.map_or(i32::MAX, |(count,)| count), limit)?;
                    let values = (&hash[..], id, seconds);
                    let added = tx.optional::<AddChallenge>(values).await?;
                    let added = added.ok_or_else(Fault::damaged)?.0;
                    intention.ends_with(tx, None).await?;
                    Ok::<_, Fault>(added)
                })
            })
            .await?;
        Ok(GetChallengeResponse {
            number: Token::parse(&number).map_err(|_| Fault::damaged())?,
            expires_at,
            public_key: None,
            party_id: None,
        })
    }

    /// `identity.AddPasskey`: the person has approved, and the authenticator of the portal has
    /// signed this one-time number of the session. One approval adds one passkey.
    ///
    /// # Errors
    /// `WLT-1364` for another site, origin or number, an owner that was not checked and an
    /// attestation that cannot be read, `WLT-1430` while access is not open, and those of the
    /// own session.
    pub async fn add_passkey(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddPasskey>,
        request: AddPasskeyRequest,
    ) -> Result<AddPasskeyResponse, Halt<IdentityError>> {
        let approval = admitted.evidence().approval();
        let approval = approval.ok_or(GeneralError::ApprovalRequired)?.id();
        let asking = Asking::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        if !crate::factors::permits(self.settings.factors_forbidden, "passkey") {
            return Err(IdentityError::ProofInvalid.into());
        }
        let done = self.enrol(ctx, &asking, approval, &request).await;
        done.map_err(|fault| fault.halt(asking.session))?;
        Ok(AddPasskeyResponse {
            passkey: IdentityPasskey {
                credential_id: request.credential_id,
                name: request.name,
            },
        })
    }

    async fn enrol(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        approval: ApprovalId,
        request: &AddPasskeyRequest,
    ) -> Result<(), Fault> {
        let operation = "identity.AddPasskey";
        let web = self.portal()?;
        self.standing(ctx, asking, (Need::Use, operation)).await?;
        let name = crate::codes::digits(&request.name);
        if name.trim().is_empty() || name.chars().count() > 40 {
            return Err(Fault::invalid("name"));
        }
        let (person, approval) = (row(asking.party.to_bytes()), row(approval.to_bytes()));
        let id = request.credential_id.as_str();
        // A repeat of the same request finds what it has made.
        let made = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let made = rx.optional::<PasskeyOfApproval>((approval,)).await;
                    made.map_err(Fault::from)
                })
            })
            .await?;
        if let Some((added, party)) = made {
            return if added == id && party == person {
                Ok(())
            } else {
                Err(GeneralError::KeyReused.into())
            };
        }
        let client = base64(request.client_data.as_str()).ok_or(REFUSED)?;
        let number =
            crate::webauthn::client_data(&client, "webauthn.create", &web.origin).ok_or(REFUSED)?;
        let attestation = base64(request.attestation.as_str()).ok_or(REFUSED)?;
        let (data, public_key) = crate::webauthn::attestation(&attestation).ok_or(REFUSED)?;
        let said = crate::webauthn::authenticator(data, &web.site).ok_or(REFUSED)?;
        if said.credential.as_deref() != Some(id) {
            return Err(REFUSED);
        }
        let key = PersonKey::new(&public_key).map_err(|_| REFUSED)?;
        let thumbprint = Word::write(&key.thumbprint());
        let sealed = self.secrets.seal(*approval.as_bytes(), name.as_bytes());
        let sealed = sealed.ok_or_else(Fault::damaged)?;
        let number = self.secrets.hash("challenge", &[number.as_bytes()]);
        let session = row(asking.session.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.passkey",
            "enrol 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            let (public, thumbprint) = (&public_key, thumbprint.as_str());
            let (sealed, count) = (&sealed, i64::from(said.counter));
            Box::pin(async move {
                let access = tx.lock::<LockAccess>(&[person]).await?;
                if !matches!(access.first(), Some((state,)) if state == "open") {
                    return Err(IdentityError::AccessBlocked.into());
                }
                let taken = tx.optional::<TakeChallenge>((&number[..], session)).await?;
                taken.ok_or(REFUSED)?;
                if tx.optional::<GuardianOf>((person,)).await?.is_some() {
                    return Err(IdentityError::GuardianNeeded.into());
                }
                let values = (
                    id,
                    person,
                    public.as_slice(),
                    thumbprint,
                    sealed.as_slice(),
                    count,
                    approval,
                );
                tx.optional::<AddPasskeyRow>(values).await?.ok_or(REFUSED)?;
                tell(tx).await
            })
        })
        .await
    }

    /// `identity.RemovePasskey`: ends a passkey, and the sessions that passkeys have opened.
    ///
    /// # Errors
    /// `WLT-0004` for a passkey that is not one of the person, and those of the own session.
    pub async fn remove_passkey(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RemovePasskey>,
        request: RemovePasskeyRequest,
    ) -> Result<RemovePasskeyResponse, Halt<IdentityError>> {
        let asking = Asking::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let done = self.withdraw(ctx, &asking, &request.credential_id).await;
        done.map_err(|fault| fault.halt(asking.session))?;
        Ok(RemovePasskeyResponse {
            credential_id: request.credential_id,
        })
    }

    async fn withdraw(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        credential: &Token,
    ) -> Result<(), Fault> {
        let operation = "identity.RemovePasskey";
        self.standing(ctx, asking, (Need::TakeAway, operation))
            .await?;
        let person = row(asking.party.to_bytes());
        let id = credential.as_str();
        self.boundaries.step_boundary(Boundary::new(
            "identity.passkey",
            "withdraw 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            Box::pin(async move {
                tx.lock::<LockAccess>(&[person]).await?;
                let found = tx.optional::<PasskeyState>((id, person)).await?;
                found.ok_or(Fault::General(GeneralError::NotFound))?;
                tx.run::<EndPasskey>((id, person)).await?;
                tell(tx).await
            })
        })
        .await
    }

    /// The passkeys of a person for the list of phones and passkeys.
    pub(crate) async fn passkeys(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Vec<IdentityPasskey>, Fault> {
        let person = row(party.to_bytes());
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let rows = rx.all::<ListPasskeys>((person,)).await;
                    rows.map_err(Fault::from)
                })
            })
            .await?;
        rows.into_iter()
            .map(|(id, sealed, approval)| {
                let name = self.secrets.open(*approval.as_bytes(), &sealed);
                let name = name.and_then(|name| String::from_utf8(name).ok());
                Ok(IdentityPasskey {
                    credential_id: Token::parse(&id).map_err(|_| Fault::damaged())?,
                    name: PersonalText::new(name.ok_or_else(Fault::damaged)?),
                })
            })
            .collect()
    }
}
