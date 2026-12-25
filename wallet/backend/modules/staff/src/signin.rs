// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sign-in and sessions (STF-001 to STF-006).

use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_contract::{Admitted, Token, UuidText};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_ids::{CredentialId, Instant, SessionId, StaffId};
use proofs::{Hash, PersonKey, Word as _};

use crate::StaffSignature;
use crate::changes::{code, person_changed, session_ended, tell};
use crate::fault::Fault;
use crate::module::{Core, asking, id, staff_row, standing, uuid_row};
use crate::queries::SigningKey;
use crate::queries::{
    AddCeremony, AddRefusal, AddSession, CountRefusals, EndDead, EndSessions, KeyByCredential,
    KeyById, ListOwnSessions, LiveSessions, LockPeople, NoteSignIn, Session, SessionRow, SetState,
    TouchSession, UseCeremony, UseKey,
};
use crate::settings::Rules;
use crate::webauthn::{decode, encode, signed, url};
use crate::{
    BeginSignInRequest, BeginSignInResponse, EndSessionRequest, EndSessionResponse,
    FinishSignInRequest, FinishSignInResponse, ListSessionsRequest, ListSessionsResponse, Outside,
    RenewTokenRequest, RenewTokenResponse, StaffError, StaffEvent, StaffPersonState, StaffSession,
    StaffSignInRefused, StaffSignedIn, TokenClaims, op,
};

/// What a request cannot show is written so.
/// `identity.keyOverlap` at its default, for the keys of the tokens of staff.
const KEY_OVERLAP: i32 = 7 * 24 * 3600;
const UNKNOWN: &str = "unknown";
/// The life of a token in milliseconds (proofs.md §2.4).
const TOKEN_LIFE: i64 = 5 * 60 * 1000;

/// A session that was made or renewed and still has no token.
struct Made {
    view: StaffSession,
    claims: TokenClaims,
}

/// What a session may still do, or why it ends.
type Verdict<T> = Result<T, StaffError>;

fn seconds(value: u32) -> Result<i32, Fault> {
    i32::try_from(value).map_err(|_| Fault::Damaged)
}

pub(crate) fn session_view(row: &SessionRow) -> Result<StaffSession, Fault> {
    let (session, person, key, place, network, started, seen, ends, ..) = row;
    Ok(StaffSession {
        id: id(*session, SessionId::from_bytes)?,
        person_id: id(*person, StaffId::from_bytes)?,
        key_id: id(*key, CredentialId::from_bytes)?,
        place: code(place)?,
        network: code(network)?,
        started_at: started.0,
        last_seen_at: seen.0,
        ends_at: ends.0,
        display: false,
        current: false,
    })
}

fn reason(error: &StaffError) -> &'static str {
    match error {
        StaffError::KeyNotAccepted => "KEY_NOT_ACCEPTED",
        StaffError::PersonNotActive => "PERSON_NOT_ACTIVE",
        StaffError::ListsTooOld => "LISTS_TOO_OLD",
        StaffError::ComputerNotKnown => "COMPUTER_NOT_KNOWN",
        _ => "STAFF_NOT_SIGNED_IN",
    }
}

/// Records a refused sign-in with its reason (STF-006). The caller commits.
async fn record<O: Outside, T>(
    core: &Core<O>,
    tx: &mut Tx<'_>,
    (person, key): (Option<StaffId>, Option<CredentialId>),
    (error, why): (StaffError, Option<&'static str>),
) -> Result<Verdict<T>, Fault> {
    let why = why.unwrap_or_else(|| reason(&error));
    let entry = SessionId::new(&*core.clock, &*core.random);
    let row = RowId::new(entry.to_bytes());
    tx.run::<AddRefusal>((row, person.map(staff_row), why))
        .await?;
    let event = StaffEvent::SignInRefused(StaffSignInRefused {
        person_id: person,
        key_id: key,
        network: code(UNKNOWN)?,
        reason_code: code(why)?,
    });
    tell(tx, entry, event).await?;
    Ok(Err(error))
}

/// Refuses keys that a stop order of the watch names; without the orders nobody is let in.
fn not_stopped<O: Outside>(core: &Core<O>, keys: [&[u8]; 2]) -> Verdict<()> {
    let stopped = core.outside.stopped().ok_or(StaffError::ListsTooOld)?;
    let named = stopped.iter().any(|s| keys.contains(&s.as_slice()));
    if named {
        return Err(StaffError::StaffNotSignedIn);
    }
    Ok(())
}

impl<O: Outside + 'static> Core<O> {
    pub(crate) async fn begin_sign_in(
        self: Arc<Self>,
        ctx: &mut Context,
        _: &Admitted<op::BeginSignIn>,
        request: BeginSignInRequest,
    ) -> Result<BeginSignInResponse, Fault> {
        let browser = decode(&request.browser_key).ok_or(Fault::invalid("browser_key"))?;
        PersonKey::new(&browser).map_err(|_| Fault::invalid("browser_key"))?;
        let mut challenge = [0_u8; 32];
        self.random.fill(&mut challenge);
        let ceremony = SessionId::new(&*self.clock, &*self.random).to_bytes();
        let core = Arc::clone(&self);
        self.boundaries.step_boundary(Boundary::new(
            "staff.signin",
            "begin_sign_in 1",
            Moment::BeforeChange,
        ));
        let made: Verdict<Instant> = ctx
            .transaction_boxed(Cause::operation("staff.BeginSignIn"), move |tx| {
                let (core, browser) = (Arc::clone(&core), browser.clone());
                Box::pin(async move {
                    let rules = core.rules(tx).await?;
                    if let Err(error) = open_to_sign_in(&rules) {
                        return record(&core, tx, (None, None), (error, None)).await;
                    }
                    let row = RowId::new(ceremony);
                    let params = (row, challenge.as_slice(), browser.as_slice());
                    let At(ends) = tx
                        .optional::<AddCeremony>(params)
                        .await?
                        .ok_or(Fault::Damaged)?
                        .0;
                    Ok::<_, Fault>(Ok(ends))
                })
            })
            .await?;
        let hex = format!("{:032x}", u128::from_be_bytes(ceremony));
        let part = |from: usize, to: usize| hex.get(from..to).ok_or(Fault::Damaged);
        let uuid = [
            part(0, 8)?,
            part(8, 12)?,
            part(12, 16)?,
            part(16, 20)?,
            part(20, 32)?,
        ];
        Ok(BeginSignInResponse {
            ceremony_id: UuidText::parse(&uuid.join("-")).map_err(|_| Fault::Damaged)?,
            challenge: encode(&challenge).ok_or(Fault::Damaged)?,
            expires_at: made?,
        })
    }

    pub(crate) async fn finish_sign_in(
        self: Arc<Self>,
        ctx: &mut Context,
        _: &Admitted<op::FinishSignIn>,
        request: FinishSignInRequest,
    ) -> Result<FinishSignInResponse, Fault> {
        let core = Arc::clone(&self);
        self.boundaries.step_boundary(Boundary::new(
            "staff.signin",
            "finish_sign_in 1",
            Moment::BeforeChange,
        ));
        let made = ctx
            .transaction_boxed(Cause::operation("staff.FinishSignIn"), move |tx| {
                let (core, request) = (Arc::clone(&core), request.clone());
                Box::pin(async move { core.sign_in(tx, &request).await })
            })
            .await?;
        let (view, token, token_expires_at) = self.tokened(ctx, made?).await?;
        Ok(FinishSignInResponse {
            session: view,
            token,
            token_expires_at,
        })
    }

    /// Checks one answer to a ceremony and opens the session. The ceremony is used up whatever
    /// the outcome, and a refusal is recorded, so the caller commits both.
    async fn sign_in(
        &self,
        tx: &mut Tx<'_>,
        request: &FinishSignInRequest,
    ) -> Result<Verdict<Made>, Fault> {
        let rules = self.rules(tx).await?;
        let ceremony = uuid_row(&request.ceremony_id.to_string());
        let ceremony = ceremony.ok_or(Fault::invalid("ceremony_id"))?;
        let ceremony = tx.optional::<UseCeremony>((ceremony,)).await?;
        if let Err(error) = open_to_sign_in(&rules) {
            return record(self, tx, (None, None), (error, None)).await;
        }
        let Some((challenge, browser)) = ceremony else {
            let why = (StaffError::StaffNotSignedIn, Some("CEREMONY_OVER"));
            return record(self, tx, (None, None), why).await;
        };
        let ceremony = (&*challenge, &*browser);
        self.of_key(tx, &rules, &request.signature, ceremony).await
    }

    /// The checks of the key that answers and of its person.
    async fn of_key(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        signature: &StaffSignature,
        (challenge, browser): (&[u8], &[u8]),
    ) -> Result<Verdict<Made>, Fault> {
        let credential = decode(&signature.credential_id).unwrap_or_default();
        let Some((key, person, public, model, thumbprint)) =
            tx.optional::<KeyByCredential>((&credential,)).await?
        else {
            let why = (StaffError::KeyNotAccepted, None);
            return record(self, tx, (None, None), why).await;
        };
        let held = tx.lock::<LockPeople>(&[person]).await?;
        let (_, state, _, dormant) = held.first().ok_or(Fault::Damaged)?;
        let who = id(person, StaffId::from_bytes)?;
        let shown = (Some(who), Some(id(key, CredentialId::from_bytes)?));
        let tries = tx.optional::<CountRefusals>((person,)).await?;
        if tries.is_none_or(|(n,)| n >= i64::from(rules.set.refusals_max)) {
            let why = (StaffError::StaffNotSignedIn, Some("TOO_MANY_TRIES"));
            return record(self, tx, shown, why).await;
        }
        let nonce_fits = decode(&signature.nonce).is_some_and(|n| n == challenge);
        let proven = nonce_fits && signed(signature, &url(challenge), &public, &self.trust);
        // The key can have ended while the person was locked.
        let active = tx.optional::<KeyById>((key,)).await?;
        let active = active.is_some_and(|row| row.5 == "active");
        if !proven || !active || !rules.set.models.contains(&model) {
            let why = (StaffError::KeyNotAccepted, None);
            return record(self, tx, shown, why).await;
        }
        let browser = PersonKey::new(browser)
            .map_err(|_| Fault::Damaged)?
            .thumbprint();
        if let Err(error) = not_stopped(self, [browser.as_bytes(), &thumbprint]) {
            return record(self, tx, shown, (error, None)).await;
        }
        if state != "active" || *dormant {
            if state == "active" {
                // 45 days without a sign-in (§3).
                tx.run::<SetState>((person, "suspended")).await?;
                let step = (Some(StaffPersonState::Active), StaffPersonState::Suspended);
                person_changed(tx, who, step, "dormant").await?;
            }
            let why = (StaffError::PersonNotActive, None);
            return record(self, tx, shown, why).await;
        }
        let live = self.live(tx, rules, who).await?;
        if live.len() >= usize::try_from(rules.set.sessions_max).unwrap_or(0) {
            let why = (StaffError::StaffNotSignedIn, Some("TOO_MANY_SESSIONS"));
            return record(self, tx, shown, why).await;
        }
        self.open_session(tx, rules, (person, key, browser))
            .await
            .map(Ok)
    }

    async fn open_session(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        (person, key, browser): (RowId, RowId, Hash),
    ) -> Result<Made, Fault> {
        let session = SessionId::new(&*self.clock, &*self.random);
        let row = RowId::new(session.to_bytes());
        let life = seconds(rules.set.session_life)?;
        let thumbprint: &[u8] = browser.as_bytes();
        tx.optional::<AddSession>((row, person, key, thumbprint, UNKNOWN, life))
            .await?;
        tx.optional::<UseKey>((key,)).await?;
        tx.run::<NoteSignIn>((person,)).await?;
        let found = tx.optional::<Session>((row,)).await?;
        let view = session_view(&found.ok_or(Fault::Damaged)?)?;
        let event = StaffEvent::SignedIn(StaffSignedIn {
            person_id: view.person_id,
            key_id: view.key_id,
            network: code(UNKNOWN)?,
        });
        tell(tx, session, event).await?;
        let claims = TokenClaims {
            session,
            staff: view.person_id,
            browser_key: browser,
            at: self.clock.now(),
        };
        Ok(Made { view, claims })
    }

    /// The open sessions of a locked person, after those that are over have been ended.
    async fn live(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        who: StaffId,
    ) -> Result<Vec<RowId>, Fault> {
        let life = seconds(rules.set.session_life)?;
        let idle = seconds(rules.set.idle_life)?;
        let params = (staff_row(who), life, idle);
        for (dead,) in tx.all::<EndDead>(params).await? {
            session_ended(tx, (who, id(dead, SessionId::from_bytes)?), "expired").await?;
        }
        let still = tx.all::<LiveSessions>((staff_row(who),)).await?;
        Ok(still.into_iter().map(|(session,)| session).collect())
    }

    /// The token of a session, which is given only if the session is still open afterwards.
    async fn tokened(
        &self,
        ctx: &mut Context,
        made: Made,
    ) -> Result<(StaffSession, Token, Instant), Fault> {
        let row = RowId::new(made.claims.session.to_bytes());
        let signer = ctx
            .read_boxed(move |rx| {
                Box::pin(async move {
                    let found = rx.optional::<SigningKey>((KEY_OVERLAP, row)).await?;
                    Ok::<_, Fault>(found)
                })
            })
            .await?;
        let (signer,) = signer.ok_or_else(Fault::unanswered)?;
        let token = self.outside.token(&made.claims, &signer).await;
        self.boundaries.step_boundary(Boundary::new(
            "staff.signin",
            "tokened 1",
            Moment::BeforeChange,
        ));
        let open = ctx
            .transaction_boxed(Cause::operation("staff.FinishSignIn"), move |tx| {
                Box::pin(async move {
                    let found = tx.optional::<Session>((row,)).await?;
                    Ok::<_, Fault>(found.is_some_and(|session| session.8))
                })
            })
            .await?;
        let token = token.ok_or_else(Fault::unanswered)?;
        if !open {
            return Err(StaffError::StaffNotSignedIn.into());
        }
        let ends = made.claims.at.unix_millis().saturating_add(TOKEN_LIFE);
        let ends = Instant::from_unix_millis(ends).map_err(|_| Fault::Damaged)?;
        Ok((made.view, token, ends))
    }

    pub(crate) async fn renew_token(
        self: Arc<Self>,
        ctx: &mut Context,
        admitted: &Admitted<op::RenewToken>,
        request: RenewTokenRequest,
    ) -> Result<RenewTokenResponse, Fault> {
        let (who, _) = asking(admitted)?;
        let core = Arc::clone(&self);
        let row = RowId::new(request.session_id.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "staff.signin",
            "renew_token 1",
            Moment::BeforeChange,
        ));
        let made = ctx
            .transaction_boxed(Cause::operation("staff.RenewToken"), move |tx| {
                let core = Arc::clone(&core);
                Box::pin(async move { core.renew(tx, who, row).await })
            })
            .await?;
        let (_, token, token_expires_at) = self.tokened(ctx, made?).await?;
        Ok(RenewTokenResponse {
            token,
            token_expires_at,
        })
    }

    async fn renew(
        &self,
        tx: &mut Tx<'_>,
        who: StaffId,
        row: RowId,
    ) -> Result<Verdict<Made>, Fault> {
        let rules = self.rules(tx).await?;
        rules.fresh()?;
        rules.open("staff.RenewToken")?;
        standing(tx, &[who], None).await?;
        let live = self.live(tx, &rules, who).await?;
        let rank = live.iter().position(|session| *session == row);
        let Some(rank) = rank else {
            return Ok(Err(StaffError::StaffNotSignedIn));
        };
        let found = tx
            .optional::<Session>((row,))
            .await?
            .ok_or(Fault::Damaged)?;
        let view = session_view(&found)?;
        let browser = <[u8; 32]>::try_from(found.9).map_err(|_| Fault::Damaged)?;
        let key = tx.optional::<KeyById>((found.2,)).await?;
        let (_, _, model, thumbprint, _, state, _) = key.ok_or(Fault::Damaged)?;
        let accepted = state == "active" && rules.set.models.contains(&model);
        let within = rank < usize::try_from(rules.set.sessions_max).unwrap_or(0);
        let verdict = rules
            .surroundings()
            .and_then(|()| not_stopped(self, [&browser, &thumbprint]))
            .and_then(|()| accepted.then_some(()).ok_or(StaffError::KeyNotAccepted))
            .and_then(|()| within.then_some(()).ok_or(StaffError::StaffNotSignedIn));
        if let Err(error) = verdict {
            tx.all::<EndSessions>((&[row],)).await?;
            session_ended(tx, (who, view.id), "not_allowed").await?;
            return Ok(Err(error));
        }
        tx.run::<TouchSession>((row,)).await?;
        let claims = TokenClaims {
            session: view.id,
            staff: who,
            browser_key: Hash::read(&url(&browser)).map_err(|_| Fault::Damaged)?,
            at: self.clock.now(),
        };
        Ok(Ok(Made { view, claims }))
    }

    pub(crate) async fn end_session(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndSession>,
        request: &EndSessionRequest,
    ) -> Result<EndSessionResponse, Fault> {
        let (who, _) = asking(admitted)?;
        let row = RowId::new(request.session_id.to_bytes());
        tx.lock::<LockPeople>(&[staff_row(who)]).await?;
        let found = tx.optional::<Session>((row,)).await?;
        let found = found.filter(|session| session.1 == staff_row(who));
        let found = found.ok_or(StaffError::StaffNotSignedIn)?;
        if !tx.all::<EndSessions>((&[row],)).await?.is_empty() {
            session_ended(tx, (who, request.session_id), "signed_out").await?;
        }
        Ok(EndSessionResponse {
            session: session_view(&found)?,
        })
    }

    pub(crate) async fn list_sessions(
        self: Arc<Self>,
        ctx: &mut Context,
        admitted: &Admitted<op::ListSessions>,
        request: ListSessionsRequest,
    ) -> Result<ListSessionsResponse, Fault> {
        let (who, _) = asking(admitted)?;
        let size = i64::from(request.page_size.unwrap_or(50).clamp(1, 100));
        let after = match &request.page_token {
            Some(token) => SessionId::parse(token.as_str())
                .map_err(|_| Fault::invalid("page_token"))?
                .to_bytes(),
            None => [0; 16],
        };
        let core = Arc::clone(&self);
        self.boundaries.step_boundary(Boundary::new(
            "staff.signin",
            "list_sessions 1",
            Moment::BeforeChange,
        ));
        let mut rows = ctx
            .transaction_boxed(Cause::operation("staff.ListSessions"), move |tx| {
                let core = Arc::clone(&core);
                Box::pin(async move {
                    let rules = core.rules(tx).await?;
                    rules.open("staff.ListSessions")?;
                    standing(tx, &[who], None).await?;
                    let life = seconds(rules.set.session_life)?;
                    let idle = seconds(rules.set.idle_life)?;
                    let more = size.saturating_add(1);
                    let params = (staff_row(who), RowId::new(after), more, life, idle);
                    Ok::<_, Fault>(tx.all::<ListOwnSessions>(params).await?)
                })
            })
            .await?;
        let next = crate::persons::next_page(&mut rows, size, |row| {
            id(row.0, SessionId::from_bytes).map(|session| session.to_string())
        })?;
        Ok(ListSessionsResponse {
            sessions: rows.iter().map(session_view).collect::<Result<_, _>>()?,
            next_page_token: next,
            as_of: self.clock.now(),
        })
    }
}

fn open_to_sign_in(rules: &Rules) -> Verdict<()> {
    if rules.stale {
        return Err(StaffError::ListsTooOld);
    }
    rules.surroundings()
}
