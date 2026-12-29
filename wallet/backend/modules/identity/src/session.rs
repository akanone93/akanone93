// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The requests of a running session (identity.md §3.4, §4.2): the next token, the end of the
//! app lock and the sign-out. Each one is checked against the session as it stands now.

use kit_class::Personal;
use kit_contract::{Admitted, Assurance, Channel, EntityRef, Halt, Principal};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{DeviceId, PartyId, SessionId};
use proofs::{Binding, Content, Word};

use crate::complete::token_end;
use crate::confirm::Sent;
use crate::module::{Fault, Outside, SignIn, TokenClaims, row};
use crate::pace::Pace;
use crate::queries::AddSignal;
use crate::queries::{
    EndSessions, LockAccess, LockDevice, LockDeviceAlone, LockScreen, LockSession, NoteToken,
    SetAssurance,
};
use crate::queries::{OwnSession, SessionRow, UnlockScreen, UseConfirmation, ViewSession};
use crate::secrets::{base64, hex};
use crate::stops::Gives;
use crate::tell::tell;
use crate::{IdentityChannel, IdentityConfirmation, IdentityError, IdentityPath, IdentityRole};
use crate::{IdentitySession, IdentitySessionEnd, IdentitySessionState, IdentityToken};
use crate::{IdentityWay, RenewTokenRequest, RenewTokenResponse, SignOutRequest, SignOutResponse};
use crate::{UnlockSessionRequest, UnlockSessionResponse, op};
use pin::PinApi;

/// How far ahead the end of an unlock confirmation may lie.
const UNLOCK_SECONDS: u64 = 5 * 60;

/// Who asks: what the token and the pass of the request have shown.
#[derive(Clone)]
pub(crate) struct Asking {
    pub(crate) session: SessionId,
    pub(crate) party: PartyId,
    /// Thumbprint of the key that signed the pass, in hexadecimal.
    pub(crate) key: String,
    pub(crate) device: Option<DeviceId>,
    /// The level that the platform asserts for this request; it can only take away.
    pub(crate) level: Option<i16>,
}

impl Asking {
    /// The same person and phone in the session that follows.
    pub(crate) fn moved_to(&self, session: SessionId) -> Self {
        Self {
            session,
            ..self.clone()
        }
    }

    pub(crate) fn of(principal: &Principal) -> Result<Self, Fault> {
        let session = principal.evidence().session();
        let session = session.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        Ok(Self {
            session: session.id(),
            party: session.party(),
            key: session.phone_key().as_str().to_owned(),
            device: principal.device().map(|device| device.id),
            level: principal.device().map(|device| match device.assurance {
                Assurance::Al0 => 0,
                Assurance::Al1 => 1,
                Assurance::Al2 => 2,
                Assurance::Al3 => 3,
            }),
        })
    }
}

/// What the request wants of its session.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Need {
    /// The next token: open access and no lock.
    Token,
    /// Something else of an unlocked session.
    Use,
    /// Also from a locked session.
    Unlocked,
    /// Of an unlocked session, to take something away: no stop order and no level is asked.
    TakeAway,
}

/// The session of the request, locked and checked.
pub(crate) struct Own {
    pub(crate) device: RowId,
    key: String,
    way: String,
    role: String,
    acting_for: Option<String>,
}

/// A refusal that leaves what was changed on the way to it in place.
pub(crate) type Verdict = Result<Own, IdentityError>;

/// Checks the session of the request with access, phone and sessions locked, in that order.
/// `also` are further sessions that the caller will change. A pass of another phone, an ended
/// lifetime and an idle app are written down here, so the caller commits also on a refusal.
pub(crate) async fn own(
    tx: &mut Tx<'_>,
    asking: &Asking,
    (need, idle, also): (Need, i32, &[RowId]),
) -> Result<Verdict, Fault> {
    own_beside(tx, asking, (need, idle, also), None).await
}

/// The same while another phone of the person is changed, which is locked with the own one.
pub(crate) async fn own_beside(
    tx: &mut Tx<'_>,
    asking: &Asking,
    (need, idle, also): (Need, i32, &[RowId]),
    phone: Option<RowId>,
) -> Result<Verdict, Fault> {
    let id = row(asking.session.to_bytes());
    let person = row(asking.party.to_bytes());
    let access = tx.lock::<LockAccess>(&[person]).await?;
    let Some((_, Some(device), ..)) = tx.optional::<OwnSession>((id, idle)).await? else {
        return Ok(Err(IdentityError::DeviceNotTrusted));
    };
    match phone {
        Some(phone) => drop(tx.lock::<LockDeviceAlone>(&[device, phone]).await?),
        None => drop(tx.lock::<LockDevice>(&[device]).await?),
    }
    let mut sessions = also.to_vec();
    sessions.push(id);
    tx.lock::<LockSession>(&sessions).await?;
    let found = tx.optional::<OwnSession>((id, idle)).await?;
    let Some((party, _, key, state, reason, way, role, acting_for, live, fresh)) = found else {
        return Ok(Err(IdentityError::DeviceNotTrusted));
    };
    let access = access.first().map(|(state,)| state.as_str());
    if state == "ended" {
        // How the session of somebody else ended is not told.
        if party != Some(person) {
            return Ok(Err(IdentityError::DeviceNotTrusted));
        }
        return Ok(Err(ended(reason.as_deref())?));
    }
    let key = key.ok_or_else(Fault::damaged)?;
    let shown = proofs::Hash::read(&key).map_err(|_| Fault::damaged())?;
    let other_phone = asking
        .device
        .is_some_and(|shown| row(shown.to_bytes()) != device);
    if party != Some(person) || hex(shown.as_bytes()) != asking.key || other_phone {
        tx.run::<EndSessions>((&[id], "risk")).await?;
        let of = (Some(id), Some(device));
        tx.run::<AddSignal>(("foreign_device", person, of.0, of.1, None))
            .await?;
        tell(tx).await?;
        return Ok(Err(IdentityError::DeviceNotTrusted));
    }
    if !matches!(access, Some("open" | "read_only")) {
        return Ok(Err(IdentityError::AccessBlocked));
    }
    if !live {
        tx.run::<EndSessions>((&[id], "expired")).await?;
        tell(tx).await?;
        return Ok(Err(ended(Some("expired"))?));
    }
    if need != Need::Unlocked && (state == "locked" || !fresh) {
        tx.run::<LockScreen>((id,)).await?;
        return Ok(Err(IdentityError::SessionLocked));
    }
    if need == Need::Token && access != Some("open") {
        return Ok(Err(IdentityError::AccessBlocked));
    }
    Ok(Ok(Own {
        device,
        key,
        way: way.ok_or_else(Fault::damaged)?,
        role,
        acting_for,
    }))
}

/// The refusal for a session that has ended.
pub(crate) fn ended(reason: Option<&str>) -> Result<IdentityError, Fault> {
    if reason == Some("blocked") {
        return Ok(IdentityError::AccessBlocked);
    }
    let reason = reason.and_then(|reason| kit_contract::Code::parse(reason).ok());
    let reason = reason.ok_or_else(Fault::damaged)?;
    Ok(IdentityError::SignedOut { reason })
}

/// The stored party for whom a session acts.
fn entity(stored: Option<String>) -> Result<Option<EntityRef>, Fault> {
    let parsed = stored.map(|text| EntityRef::parse(&text).map_err(|_| Fault::damaged()));
    parsed.transpose()
}

/// A stored session as the person sees it.
pub(crate) fn view(
    found: SessionRow,
    party: PartyId,
    current: Option<SessionId>,
) -> Result<IdentitySession, Fault> {
    let (
        id,
        device,
        channel,
        path,
        state,
        reason,
        way,
        place,
        created,
        signed,
        last,
        ends,
        over,
        role,
        acting_for,
    ) = found;
    let id = SessionId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged())?;
    let device = device
        .map(|device| DeviceId::from_bytes(*device.as_bytes()).map_err(|_| Fault::damaged()))
        .transpose()?;
    Ok(IdentitySession {
        id,
        party_id: Some(party),
        device_id: device,
        channel: IdentityChannel::of(&channel).ok_or_else(Fault::damaged)?,
        path: IdentityPath::of(&path).ok_or_else(Fault::damaged)?,
        state: IdentitySessionState::of(&state).ok_or_else(Fault::damaged)?,
        end_reason: reason.and_then(|reason| IdentitySessionEnd::of(&reason)),
        way: way.and_then(|way| IdentityWay::of(&way)),
        role: IdentityRole::of(&role),
        acting_for: entity(acting_for)?,
        browser: None,
        place: place.map(Personal::new),
        current: Some(id) == current,
        created_at: created.0,
        signed_in_at: signed.map(|At(at)| at),
        last_token_at: last.map(|At(at)| at),
        expires_at: ends.0,
        ended_at: over.map(|At(at)| at),
    })
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    pub(crate) fn idle(&self) -> i32 {
        i32::try_from(self.settings.idle_seconds).unwrap_or(0)
    }

    /// Checks the session in its own transaction, which stays also when it refuses.
    pub(crate) async fn standing(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        (need, operation): (Need, &'static str),
    ) -> Result<Own, Fault> {
        if matches!(need, Need::Use | Need::Token) {
            let who = (Some(asking.party), Some(asking.key.as_str()));
            self.may_give(ctx, who, Gives::Access).await?;
        }
        let idle = self.idle();
        self.boundaries.step_boundary(Boundary::new(
            "identity.session",
            "standing 1",
            Moment::BeforeChange,
        ));
        let least = i16::from(self.settings.min_assurance);
        let verdict = ctx
            .transaction_boxed(Cause::operation(operation), |tx| {
                Box::pin(async move {
                    let verdict = own(tx, asking, (need, idle, &[])).await?;
                    if let (Ok(held), Some(level)) = (&verdict, asking.level) {
                        let values = (held.device, level, least);
                        tx.run::<SetAssurance>(values).await?;
                        tell(tx).await?;
                    }
                    Ok::<_, Fault>(verdict)
                })
            })
            .await?;
        Ok(verdict?)
    }

    /// `identity.RenewToken`: the next token of an active session, for a new signature of its
    /// phone key.
    ///
    /// # Errors
    /// `WLT-1380` for an ended session, `WLT-1381` for a locked one, `WLT-1370` for the pass of
    /// another phone, `WLT-1430` while access is not open.
    pub async fn renew_token(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RenewToken>,
        _request: RenewTokenRequest,
    ) -> Result<RenewTokenResponse, Halt<IdentityError>> {
        let asking = Asking::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let token = self.next_token(ctx, &asking).await;
        let token = token.map_err(|fault| fault.halt(asking.session))?;
        Ok(RenewTokenResponse { token })
    }

    pub(crate) async fn next_token(
        &self,
        ctx: &mut Context,
        asking: &Asking,
    ) -> Result<IdentityToken, Fault> {
        let operation = "identity.RenewToken";
        if self.of_browser(ctx, asking.session).await? {
            return self.next_web_token(ctx, asking).await;
        }
        let held = self.standing(ctx, asking, (Need::Token, operation)).await?;
        let claims = TokenClaims {
            session: asking.session,
            party: asking.party,
            device: Some(
                DeviceId::from_bytes(*held.device.as_bytes()).map_err(|_| Fault::damaged())?,
            ),
            key: held.key,
            way: IdentityWay::of(&held.way).ok_or_else(Fault::damaged)?,
            channel: crate::IdentityChannel::App,
            until: None,
            at: self.clock.now(),
            role: IdentityRole::of(&held.role).ok_or_else(Fault::damaged)?,
            acting_for: entity(held.acting_for)?,
        };
        let token = self.signed_token(ctx, &claims, Pace::Renewal).await?;
        self.may_hand_out(ctx, &claims, Gives::Access).await?;
        // The session may have ended while the token was made: then nobody gets it.
        let idle = self.idle();
        let id = row(asking.session.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.session",
            "next_token 1",
            Moment::BeforeChange,
        ));
        let verdict = ctx
            .transaction_boxed(Cause::operation(operation), |tx| {
                Box::pin(async move {
                    let verdict = own(tx, asking, (Need::Token, idle, &[])).await?;
                    if verdict.is_ok() {
                        tx.run::<NoteToken>((id,)).await?;
                    }
                    Ok::<_, Fault>(verdict)
                })
            })
            .await?;
        verdict?;
        Ok(IdentityToken {
            token,
            expires_at: token_end(claims.at)?,
        })
    }

    /// `identity.SignOut`. Ends the session of the request at once; a repeat changes nothing.
    ///
    /// # Errors
    /// `WLT-1370` for the pass of another phone, which ends the session too.
    pub async fn sign_out(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SignOut>,
        _request: SignOutRequest,
    ) -> Result<SignOutResponse, Halt<IdentityError>> {
        let asking = Asking::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let (idle, id) = (self.idle(), row(asking.session.to_bytes()));
        if admitted.principal().channel() == Channel::Ussd {
            let done = self.leave_ussd(ctx, &asking).await;
            done.map_err(|fault| fault.halt(asking.session))?;
            return Ok(SignOutResponse {
                session_id: asking.session,
            });
        }
        if self
            .of_browser(ctx, asking.session)
            .await
            .map_err(|fault| fault.halt(asking.session))?
        {
            let done = self.leave_web(ctx, &asking).await;
            done.map_err(|fault| fault.halt(asking.session))?;
            return Ok(SignOutResponse {
                session_id: asking.session,
            });
        }
        let of = &asking;
        self.boundaries.step_boundary(Boundary::new(
            "identity.session",
            "sign_out 1",
            Moment::BeforeChange,
        ));
        let done = ctx
            .transaction_boxed(Cause::operation("identity.SignOut"), |tx| {
                Box::pin(async move {
                    let verdict = own(tx, of, (Need::Unlocked, idle, &[])).await?;
                    if verdict.is_ok() {
                        tx.run::<EndSessions>((&[id], "signed_out")).await?;
                        tell(tx).await?;
                    }
                    Ok::<_, Fault>(verdict.err())
                })
            })
            .await
            .map_err(|fault| fault.halt(asking.session))?;
        match done {
            Some(error @ IdentityError::DeviceNotTrusted) => Err(error.into()),
            // A repeat of the own sign-out succeeds; a session that ended for another reason
            // says so.
            Some(IdentityError::SignedOut { reason }) if reason.as_str() != "signed_out" => {
                Err(IdentityError::SignedOut { reason }.into())
            }
            _ => Ok(SignOutResponse {
                session_id: asking.session,
            }),
        }
    }

    /// The content that a confirmation names, if it is one for this session that ends soon.
    fn unlock_binding(
        &self,
        session: SessionId,
        confirmation: &IdentityConfirmation,
    ) -> Result<Binding, Fault> {
        let wrong = || Fault::Refused(IdentityError::ProofInvalid);
        let content = match confirmation {
            IdentityConfirmation::Evidence(evidence) => {
                let bytes = base64(evidence.as_str()).ok_or_else(wrong)?;
                Sent::read(&bytes)?.content.into_bytes()
            }
            IdentityConfirmation::SealedPin(sealed) => {
                base64(sealed.content.as_str()).ok_or_else(wrong)?
            }
        };
        let content = Content::read(&content).map_err(|_| wrong())?;
        let binding = content.binding();
        let now = self.now()?.as_millis();
        let latest = now.saturating_add(UNLOCK_SECONDS.saturating_mul(1000));
        let until = binding.until.as_millis();
        let named = Word::write(&binding.reference) == session.to_string();
        if !named || until <= now || until > latest {
            return Err(wrong());
        }
        Ok(binding.clone())
    }
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// `identity.UnlockSession`: finger, face or PIN over the content `sign_in` of this session,
    /// which ends within 5 min and counts once.
    ///
    /// # Errors
    /// `WLT-1365` for a confirmation that does not hold, those of the PIN service, and those of
    /// [`renew_token`](Self::renew_token) but the lock.
    pub async fn unlock_session(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UnlockSession>,
        request: UnlockSessionRequest,
    ) -> Result<UnlockSessionResponse, Halt<IdentityError>> {
        let asking = Asking::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let done = self.unlock(ctx, admitted.deadline(), &asking, &request.confirmation);
        let session = done.await.map_err(|fault| fault.halt(asking.session))?;
        Ok(UnlockSessionResponse { session })
    }

    async fn unlock(
        &self,
        ctx: &mut Context,
        deadline: kit_ids::Instant,
        asking: &Asking,
        confirmation: &IdentityConfirmation,
    ) -> Result<IdentitySession, Fault> {
        let operation = "identity.UnlockSession";
        let need = (Need::Unlocked, operation);
        let held = self.standing(ctx, asking, need).await?;
        let binding = self.unlock_binding(asking.session, confirmation)?;
        let person = row(asking.party.to_bytes());
        let phone = self.phone(ctx, (Some(person), Some(held.device))).await?;
        let of = (asking.session, &binding, operation);
        let confirmed = self
            .confirmed(ctx, deadline, of, (&phone, confirmation))
            .await?;
        let who = (Some(asking.party), Some(asking.key.as_str()));
        self.may_give(ctx, who, Gives::Access).await?;
        let (idle, id) = (self.idle(), row(asking.session.to_bytes()));
        let used = &confirmed.used[..];
        self.boundaries.step_boundary(Boundary::new(
            "identity.session",
            "unlock 1",
            Moment::BeforeChange,
        ));
        let found = ctx
            .transaction_boxed(Cause::operation(operation), |tx| {
                Box::pin(async move {
                    if let Err(error) = own(tx, asking, (Need::Unlocked, idle, &[])).await? {
                        return Ok::<_, Fault>(Err(error));
                    }
                    let once = tx.optional::<UseConfirmation>((used, id)).await?;
                    if once.is_none() {
                        return Ok(Err(IdentityError::ProofInvalid));
                    }
                    tx.run::<UnlockScreen>((id,)).await?;
                    let found = tx.optional::<ViewSession>((id,)).await?;
                    Ok(Ok(found.ok_or_else(Fault::damaged)?))
                })
            })
            .await??;
        view(found, asking.party, Some(asking.session))
    }
}
