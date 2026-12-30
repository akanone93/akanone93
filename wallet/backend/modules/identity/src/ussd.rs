// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! USSD (identity.md §4.10, `IDN-110` to `IDN-112`, `PRF-022`): a session begins only with the
//! statement of the gateway that somebody has dialled, and its private pages open with the PIN
//! that was typed in that session. An approval on USSD is checked in `ussd_approval`.

use kit_contract::{Admitted, Base64, Call, Halt, Module, PersonalText, Principal};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartyId, SessionId};
use pin::{PinApi, PinEnvelope, PinMaker, PinPurpose};
use proofs::{Binding, Channel, Content, Enrolled, Entry, Evidence, Known, Method, SignedBytes};
use proofs::{Statement, UssdInput, Word};

use crate::complete::{token_end, uuid};
use crate::confirm::checked_pin;
use crate::module::{Fault, Gateway, Outside, SignIn, TokenClaims, row, unanswered};
use crate::op;
use crate::pace::Pace;
use crate::queries::{AddSignal, AddUssdSession, CountAttempt, EndSessions, FindAccess};
use crate::queries::{FindSession, GuardianOf, LockAccess, LockAccessAlone, LockSession};
use crate::queries::{OpenUssdPages, OwnSession, UseConfirmation, UssdSessions};
use crate::risk::SigningIn;
use crate::secrets::base64;
use crate::session::Asking;
use crate::stops::Gives;
use crate::tell::tell;
use crate::{IdentityChannel, IdentityError, IdentityRole, IdentitySealedPin, IdentityToken};
use crate::{IdentityUssdStart, IdentityWay, StartUssdSessionRequest, StartUssdSessionResponse};
use crate::{VerifyUssdPinRequest, VerifyUssdPinResponse};

const WRONG: Fault = Fault::Refused(IdentityError::ProofInvalid);

/// A session on USSD that runs.
struct Line {
    party: PartyId,
    /// The ID of the session of the operator.
    operator: String,
    ends: Instant,
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    fn gateway(&self) -> Result<&Gateway, Fault> {
        self.trust.gateway.as_ref().ok_or(WRONG)
    }

    fn time(&self) -> Result<proofs::Instant, Fault> {
        u64::try_from(self.clock.now().unix_millis())
            .ok()
            .and_then(|millis| proofs::Instant::from_millis(millis).ok())
            .ok_or_else(Fault::damaged)
    }

    /// What the gateway has signed, if it is a statement of its key that runs now.
    pub(crate) fn seen(&self, statement: &Base64) -> Result<UssdInput, Fault> {
        let gateway = self.gateway()?;
        let text = base64(statement.as_str()).and_then(|bytes| String::from_utf8(bytes).ok());
        let cell = proofs::CellId::read(&self.trust.cell.to_string()).map_err(|_| WRONG)?;
        let expected = proofs::Expected {
            issuer: &gateway.issuer,
            audience: &self.trust.audience,
            cell: &cell,
            env: self.trust.env,
            now: self.time()?,
            tolerance: proofs::Tolerance::default(),
        };
        let unused = Statement::received(text.ok_or(WRONG)?)
            .verify::<UssdInput>(&expected, &gateway.keys)
            .map_err(|_| WRONG)?;
        let usage = unused.entry().entered();
        // Used once by what it opens: the database holds a session and its PIN to one use.
        let checked = unused.use_once(usage).map_err(|_| WRONG)?;
        Ok(checked.body().clone())
    }

    /// `identity.StartUssdSession`: the number that the gateway has signed gets a session without
    /// PIN, and an earlier one of the number ends. An unknown number sees the public pages.
    ///
    /// # Errors
    /// `WLT-1431` for input beside the code, `WLT-1365` without the statement of the gateway,
    /// `WLT-1351` where USSD is not allowed, `WLT-1430` while access is not open, and a child's
    /// refusal.
    pub async fn start_ussd_session(
        &self,
        ctx: &mut Context,
        _admitted: &Admitted<op::StartUssdSession>,
        request: StartUssdSessionRequest,
    ) -> Result<StartUssdSessionResponse, Halt<IdentityError>> {
        let session = SessionId::new(&*self.clock, &*self.random);
        let done = self.dialled(ctx, session, &request).await;
        done.map_err(|fault| fault.halt(session))
    }

    async fn dialled(
        &self,
        ctx: &mut Context,
        session: SessionId,
        request: &StartUssdSessionRequest,
    ) -> Result<StartUssdSessionResponse, Fault> {
        // Whatever came with the code is neither checked nor stored.
        if request.extra_input {
            return Err(IdentityError::PinInDialString.into());
        }
        let said = self.seen(&request.statement)?;
        let phone = &request.phone;
        let number = proofs::Phone::read(crate::codes::digits(phone)).map_err(|_| WRONG)?;
        said.proves_start(&said.session, &number)
            .map_err(|_| WRONG)?;
        self.pace_of(ctx, phone).await?;
        let Some(party) = self.outside.person_of(phone).await else {
            return Ok(public_pages());
        };
        let allowed = self.outside.ussd_access(party).await;
        if !allowed.ok_or_else(unanswered)? {
            return Err(IdentityError::RefusedByCheck.into());
        }
        self.may_give(ctx, (Some(party), None), Gives::Access)
            .await?;
        let operator = said.session.as_str().to_owned();
        let Some(ends) = self.open_line(ctx, session, party, &operator).await? else {
            return Ok(public_pages());
        };
        let line = Line {
            party,
            operator,
            ends,
        };
        let token = self
            .line_token(ctx, session, &line, IdentityWay::None)
            .await?;
        Ok(StartUssdSessionResponse {
            start: IdentityUssdStart::Menu,
            session_id: Some(session),
            token: Some(token),
            language: None,
            attempts_left: None,
            wait_until: None,
        })
    }

    async fn pace_of(&self, ctx: &mut Context, phone: &PersonalText) -> Result<(), Fault> {
        let number = crate::codes::digits(phone);
        let hash = self.secrets.hash("ussd-number", &[number.as_bytes()]);
        let limit = self.settings.number_attempts;
        self.boundaries.step_boundary(Boundary::new(
            "identity.ussd",
            "pace_of 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.StartUssdSession"), |tx| {
            Box::pin(async move {
                let counted = tx.optional::<CountAttempt>(("number", &hash[..])).await?;
                crate::codes::within(counted.map_or(i32::MAX, |(count,)| count), limit)
            })
        })
        .await
    }

    /// The session, or nothing for a person without access.
    async fn open_line(
        &self,
        ctx: &mut Context,
        session: SessionId,
        party: PartyId,
        operator: &str,
    ) -> Result<Option<Instant>, Fault> {
        let (id, person) = (row(session.to_bytes()), row(party.to_bytes()));
        let seconds = i32::try_from(self.settings.ussd_session_seconds).unwrap_or(0);
        self.boundaries.step_boundary(Boundary::new(
            "identity.ussd",
            "open_line 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.StartUssdSession"), |tx| {
            Box::pin(async move { replace_line(tx, (id, person), operator, seconds).await })
        })
        .await
    }

    async fn line_token(
        &self,
        ctx: &mut Context,
        session: SessionId,
        line: &Line,
        way: IdentityWay,
    ) -> Result<IdentityToken, Fault> {
        let at = self.clock.now();
        let claims = TokenClaims {
            session,
            party: line.party,
            device: None,
            key: line.operator.clone(),
            way,
            channel: IdentityChannel::Ussd,
            at,
            until: Some(line.ends),
            role: IdentityRole::Customer,
            acting_for: None,
        };
        let token = self.signed_token(ctx, &claims, Pace::SignIn).await?;
        self.may_hand_out(ctx, &claims, Gives::Access).await?;
        Ok(IdentityToken {
            token,
            expires_at: token_end(at)?.min(line.ends),
        })
    }

    /// `identity.SignOut` when the session of the operator ends.
    pub(crate) async fn leave_ussd(&self, ctx: &mut Context, asking: &Asking) -> Result<(), Fault> {
        let id = row(asking.session.to_bytes());
        let person = row(asking.party.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.ussd",
            "leave_ussd 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.SignOut"), |tx| {
            Box::pin(async move {
                tx.lock::<LockAccess>(&[person]).await?;
                tx.lock::<LockSession>(&[id]).await?;
                let found = tx.optional::<FindSession>((id,)).await?;
                let own = found.is_some_and(|found| found.1 == Some(person) && found.3 == "ussd");
                if !own {
                    return Err(IdentityError::DeviceNotTrusted.into());
                }
                tx.run::<EndSessions>((&[id], "signed_out")).await?;
                tell(tx).await
            })
        })
        .await
    }

    /// The session on USSD that runs and has no PIN yet.
    async fn line(&self, ctx: &mut Context, session: SessionId) -> Result<Line, Fault> {
        let id = row(session.to_bytes());
        let (found, own) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<FindSession>((id,)).await?;
                    Ok::<_, Fault>((found, rx.optional::<OwnSession>((id, 0)).await?))
                })
            })
            .await?;
        let failed = || Fault::Refused(IdentityError::SignInFailed);
        let (state, party, _, path, _, At(ends), live) = found.ok_or_else(failed)?;
        let (_, _, operator, _, _, way, ..) = own.ok_or_else(failed)?;
        if state != "active" || path != "ussd" || !live || way.as_deref() != Some("none") {
            return Err(failed());
        }
        let party = party.ok_or_else(Fault::damaged)?;
        Ok(Line {
            party: PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::damaged())?,
            operator: operator.ok_or_else(Fault::damaged)?,
            ends,
        })
    }
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// `identity.VerifyUssdPin`: the PIN with the purpose `view` opens the private pages for the
    /// rest of this session. It approves nothing.
    ///
    /// # Errors
    /// `WLT-1350` for a session that does not wait for a PIN, `WLT-1365` without the statement
    /// of the gateway or for another content, and those of the PIN service.
    pub async fn verify_ussd_pin(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::VerifyUssdPin>,
        request: VerifyUssdPinRequest,
    ) -> Result<VerifyUssdPinResponse, Halt<IdentityError>> {
        let session = request.session_id;
        let done = self.view(ctx, admitted.deadline(), session, &request.sealed_pin);
        done.await.map_err(|fault| fault.halt(session))
    }

    async fn view(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        session: SessionId,
        sealed: &IdentitySealedPin,
    ) -> Result<VerifyUssdPinResponse, Fault> {
        let line = self.line(ctx, session).await?;
        // A phone on USSD has no key: a signature says that this is not from such a line.
        if sealed.signature.is_some() || sealed.to_name.is_some() {
            return Err(WRONG);
        }
        let statement = sealed.ussd_input.as_ref().ok_or(WRONG)?;
        let envelope = base64(sealed.envelope.as_str()).ok_or(WRONG)?;
        let operator = proofs::Text::read(&line.operator).map_err(|_| Fault::damaged())?;
        self.seen(statement)?
            .proves_secret(&operator, &envelope)
            .map_err(|_| WRONG)?;
        let text = |value: &Base64| {
            base64(value.as_str())
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .ok_or(WRONG)
        };
        let (content, shown) = (text(&sealed.content)?, text(&sealed.shown)?);
        let binding = view_binding(&content, session, (self.time()?, line.ends))?;
        self.release(&shown).map_err(|_| WRONG)?;
        let proof = self.ask_pin(ctx, deadline, &line, sealed).await?;
        let evidence = self.seen_pin(&line, &binding, (&content, &shown), &proof)?;
        let signing = SigningIn {
            session,
            party: line.party,
            device: None,
            channel: crate::IdentityChannel::Ussd,
            way: IdentityWay::Pin,
        };
        self.sign_in_allowed(ctx, signing).await?;
        self.may_give(ctx, (Some(line.party), None), Gives::Access)
            .await?;
        self.open_pages(ctx, session, &line, (&content, &evidence))
            .await?;
        let token = self
            .line_token(ctx, session, &line, IdentityWay::Pin)
            .await?;
        Ok(VerifyUssdPinResponse { token })
    }

    async fn ask_pin(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        line: &Line,
        sealed: &IdentitySealedPin,
    ) -> Result<String, Fault> {
        let caller = Principal::module(self.trust.cell, Module::Identity, "identity.VerifyUssdPin")
            .ok_or_else(Fault::damaged)?;
        // The same envelope of the same session gets the stored answer of the PIN service.
        let envelope = sealed.envelope.as_str().as_bytes();
        let hash = self
            .secrets
            .hash("pin", &[line.operator.as_bytes(), envelope]);
        let call = Call::new(caller, deadline).with_key(uuid(&hash).ok_or_else(Fault::damaged)?);
        let admitted = Admitted::<pin::op::CheckPin>::check(&call)?;
        let request = pin::CheckPinRequest {
            party_id: line.party,
            purpose: PinPurpose::View,
            maker: PinMaker::UssdInput(sealed.ussd_input.clone().ok_or(WRONG)?),
            envelope: PinEnvelope {
                envelope: sealed.envelope.clone(),
                content: sealed.content.clone(),
                shown: sealed.shown.clone(),
            },
            approval_id: None,
            proofs: Vec::new(),
        };
        let answer = match self.pin.check_pin(&mut (), &admitted, request).await {
            Ok(answer) => answer,
            Err(halt) => {
                let halted = halt.pass();
                let envelope = sealed.envelope.as_str();
                let of = (line.party, None);
                self.pin_refused(ctx, of, envelope, &halted).await?;
                return Err(Fault::Below(halted));
            }
        };
        let proof = base64(answer.pin_proof.as_str()).ok_or(WRONG)?;
        String::from_utf8(proof).map_err(|_| WRONG)
    }

    /// The word of the PIN service over exactly this page of this session; what is kept of it.
    fn seen_pin(
        &self,
        line: &Line,
        binding: &Binding,
        (content, shown): (&str, &str),
        proof: &str,
    ) -> Result<Vec<u8>, Fault> {
        let cell = proofs::CellId::read(&self.trust.cell.to_string()).map_err(|_| WRONG)?;
        let now = self.time()?;
        let checked = checked_pin(proof, &self.trust, &cell, now)?;
        let device = proofs::Text::read(&line.operator).map_err(|_| Fault::damaged())?;
        let person = Enrolled {
            person: Word::read(&line.party.to_string()).map_err(|_| Fault::damaged())?,
            phone_key: None,
            approval_key: None,
        };
        let releases = proofs::Releases::new(self.trust.releases.clone()).map_err(|_| WRONG)?;
        let signed = SignedBytes::new(&cell, content.as_bytes(), shown.as_bytes());
        let evidence = Evidence {
            content: content.as_bytes(),
            shown: shown.as_bytes(),
            challenge: signed.challenge(),
            device: &device,
            method: Method::UssdPin { proof: &checked },
        };
        let known = Known {
            cell: &cell,
            person: &person,
            releases: &releases,
            now,
        };
        let unspent = evidence
            .verify(Entry::View, binding, &known)
            .map_err(|_| WRONG)?;
        let usage = unspent.entry().entered();
        unspent.use_once(usage).map_err(|_| WRONG)?;
        Ok([content, shown, proof].join("\n").into_bytes())
    }

    async fn open_pages(
        &self,
        ctx: &mut Context,
        session: SessionId,
        line: &Line,
        (content, evidence): (&str, &[u8]),
    ) -> Result<(), Fault> {
        let (id, person) = (row(session.to_bytes()), row(line.party.to_bytes()));
        let used = self.secrets.hash("confirmed", &[content.as_bytes()]);
        self.boundaries.step_boundary(Boundary::new(
            "identity.ussd",
            "open_pages 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.VerifyUssdPin"), |tx| {
            Box::pin(async move {
                let access = tx.lock::<LockAccess>(&[person]).await?;
                if !matches!(access.first(), Some((state,)) if state == "open" || state == "read_only")
                {
                    return Err(IdentityError::AccessBlocked.into());
                }
                tx.lock::<LockSession>(&[id]).await?;
                tx.optional::<UseConfirmation>((&used[..], id))
                    .await?
                    .ok_or(WRONG)?;
                let opened = tx.optional::<OpenUssdPages>((id, evidence)).await?;
                opened.ok_or(Fault::Refused(IdentityError::SignInFailed))?;
                let values = ("signed_in", person, Some(id), None, None);
                tx.run::<AddSignal>(values).await?;
                tell(tx).await
            })
        })
        .await
    }
}

/// Ends the earlier session of the person and begins this one.
async fn replace_line(
    tx: &mut Tx<'_>,
    (id, person): (RowId, RowId),
    operator: &str,
    seconds: i32,
) -> Result<Option<Instant>, Fault> {
    // Alone, so that two dialled sessions of one number cannot both run.
    let access = tx.lock::<LockAccessAlone>(&[person]).await?;
    if access.is_empty() {
        return Ok(None);
    }
    let access = tx.optional::<FindAccess>((person,)).await?;
    if !access.is_some_and(|(state, ..)| matches!(state.as_str(), "open" | "read_only")) {
        return Err(IdentityError::AccessBlocked.into());
    }
    if tx.optional::<GuardianOf>((person,)).await?.is_some() {
        return Err(IdentityError::GuardianNeeded.into());
    }
    let running = tx.all::<UssdSessions>((person,)).await?;
    let running: Vec<RowId> = running.into_iter().map(|(id,)| id).collect();
    tx.lock::<LockSession>(&running).await?;
    tx.run::<EndSessions>((&running, "replaced")).await?;
    let values = (id, person, operator, seconds);
    let added = tx.optional::<AddUssdSession>(values).await?;
    // A statement of the gateway opens one session.
    let (At(ends),) = added.ok_or(WRONG)?;
    tell(tx).await?;
    Ok(Some(ends))
}

/// The page over the content `view` of this session, which ends no later than the session.
fn view_binding(
    content: &str,
    session: SessionId,
    (now, ends): (proofs::Instant, Instant),
) -> Result<Binding, Fault> {
    let read = Content::read(content.as_bytes()).map_err(|_| WRONG)?;
    let binding = read.binding().clone();
    let until = i64::try_from(binding.until.as_millis()).map_err(|_| WRONG)?;
    let named = Word::write(&binding.reference) == session.to_string();
    let made = proofs::content(&Entry::View, &binding, Channel::Ussd).map_err(|_| WRONG)?;
    made.compare(content.as_bytes()).map_err(|_| WRONG)?;
    if !named || binding.until <= now || until > ends.unix_millis() {
        return Err(WRONG);
    }
    Ok(binding)
}

fn public_pages() -> StartUssdSessionResponse {
    StartUssdSessionResponse {
        start: IdentityUssdStart::Public,
        session_id: None,
        token: None,
        language: None,
        attempts_left: None,
        wait_until: None,
    }
}
