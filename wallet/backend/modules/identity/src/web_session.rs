// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sessions of a browser (`IDN-092`): the completion of its sign-in with a passkey or with
//! the yes of the phone, and the tokens while it is used.

use crate::IdentityMethod;
use crate::complete::{token_end, uuid};
use crate::module::{Fault, Outside, SignIn, TokenClaims, row};
use crate::pace::Pace;
use crate::queries::AddEvidence;
use crate::queries::{
    ActivateWeb, AddState, ApprovalById, EndPasskey, EndSessions, FindAccess, FindPasskey,
    FindSession, GuardianOf, LockAccess, LockDevice, LockSession, NoteToken, OwnSession,
    TakeChallenge, UsePasskey, WebBySession,
};
use crate::risk::SigningIn;
use crate::secrets::{base64, hex};
use crate::session::{Asking, Need, ended};
use crate::stops::Gives;
use crate::tell::tell;
use crate::verify::sha256;
use crate::{
    CompleteSignInRequest, CompleteSignInResponse, IdentityChannel, IdentityError,
    IdentityPasskeyAnswer, IdentityPath, IdentityRole, IdentityRoleChoice, IdentitySession,
    IdentitySessionState, IdentityToken, IdentityWay,
};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartyId, SessionId};
use proofs::Word;

/// What the proof of a browser sign-in has shown.
struct Shown {
    party: RowId,
    way: IdentityWay,
    evidence: Vec<u8>,
    /// What the activation still has to use up.
    uses: Uses,
}

enum Uses {
    /// What the bank has said; the database holds the session to it.
    Bank,
    Passkey {
        id: String,
        number: [u8; 32],
        counter: i64,
    },
    Yes {
        approval: RowId,
        /// The evidence as it is kept with the approval: for the person and for the watch.
        copies: (Vec<u8>, Vec<u8>),
    },
}

const FAILED: Fault = Fault::Refused(IdentityError::WebSignInFailed);
const PASSKEY: Fault = Fault::Refused(IdentityError::PasskeyInvalid);

/// Only the key that began the sign-in ends it.
fn only_its_key(thumbprint: &str, browser: Option<&kit_contract::Hash>) -> Result<(), Fault> {
    let begun = proofs::Hash::read(thumbprint).ok();
    let begun = begun.map(|print| hex(print.as_bytes()));
    let shown = browser.map(kit_contract::Hash::as_str);
    if shown.is_none() || begun.as_deref() != shown {
        return Err(FAILED);
    }
    Ok(())
}

/// Whether the person may have a session in a browser now.
pub(crate) async fn may_enter(tx: &mut Tx<'_>, person: RowId) -> Result<(), Fault> {
    if tx.optional::<GuardianOf>((person,)).await?.is_some() {
        return Err(IdentityError::GuardianNeeded.into());
    }
    let access = tx.optional::<FindAccess>((person,)).await?;
    if !access.is_some_and(|(state, ..)| matches!(state.as_str(), "open" | "read_only")) {
        return Err(IdentityError::AccessBlocked.into());
    }
    Ok(())
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.CompleteSignIn` of a browser: a passkey, or the yes of the phone that scanned.
    pub(crate) async fn finish_web(
        &self,
        ctx: &mut Context,
        request: &CompleteSignInRequest,
        (ends, external): (Instant, bool),
        browser: Option<&kit_contract::Hash>,
    ) -> Result<CompleteSignInResponse, Fault> {
        if request.confirmation.is_some() || request.replaced_device_id.is_some() {
            return Err(Fault::invalid("confirmation"));
        }
        let session = request.session_id;
        let id = row(session.to_bytes());
        let web = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.optional::<WebBySession>((id,))
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        let (thumbprint, scanner, approval, _, evidence) = web.ok_or(FAILED)?;
        // A sign-in at the bank ends with what the bank has said, and in no other way.
        if external && request.passkey.is_some() {
            return Err(IdentityError::ExternalSignInFailed.into());
        }
        let shown = match &request.passkey {
            Some(answer) => self.by_passkey(ctx, id, answer).await?,
            None if external => {
                only_its_key(&thumbprint, browser)?;
                let (party, evidence) = self.named_by_bank(ctx, session).await?;
                Shown {
                    party,
                    way: IdentityWay::Code,
                    evidence,
                    uses: Uses::Bank,
                }
            }
            None => match (scanner, approval, evidence) {
                (Some(party), Some(approval), Some(evidence)) => {
                    only_its_key(&thumbprint, browser)?;
                    let uses = self.copies(party, approval, &evidence)?;
                    Shown {
                        party,
                        way: IdentityWay::Code,
                        evidence,
                        uses,
                    }
                }
                _ => return Err(FAILED),
            },
        };
        let party = PartyId::from_bytes(*shown.party.as_bytes()).map_err(|_| Fault::damaged())?;
        let signing = SigningIn {
            session,
            party,
            device: None,
            channel: IdentityChannel::Business,
            way: shown.way,
        };
        self.sign_in_allowed(ctx, signing).await?;
        let at = self.clock.now();
        let claims = TokenClaims {
            session,
            party,
            device: None,
            key: thumbprint.clone(),
            way: shown.way,
            channel: IdentityChannel::Business,
            at,
            until: Some(ends),
            role: IdentityRole::Customer,
            acting_for: None,
        };
        let token = self.signed_token(ctx, &claims, Pace::SignIn).await?;
        self.may_hand_out(ctx, &claims, Gives::Access).await?;
        let way = shown.way;
        let times = self.enter(ctx, id, &thumbprint, shown).await?;
        Ok(browser_session(
            session,
            party,
            way,
            times,
            token,
            token_end(at)?,
        ))
    }

    fn copies(&self, party: RowId, approval: RowId, evidence: &[u8]) -> Result<Uses, Fault> {
        let party = PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::damaged())?;
        let kept = self.seal_for_person(party, approval, evidence);
        let watched = self.seal_for_watch(approval, evidence);
        let copies = kept.zip(watched).ok_or_else(Fault::damaged)?;
        Ok(Uses::Yes { approval, copies })
    }

    async fn by_passkey(
        &self,
        ctx: &mut Context,
        id: RowId,
        answer: &IdentityPasskeyAnswer,
    ) -> Result<Shown, Fault> {
        if !crate::factors::permits(self.settings.factors_forbidden, "passkey") {
            return Err(PASSKEY);
        }
        let web = self.portal()?;
        let credential = answer.credential_id.as_str();
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<FindPasskey>((credential,)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let (party, public, counted) = found.ok_or(PASSKEY)?;
        let bytes = |text: &str| base64(text).ok_or(PASSKEY);
        let client = bytes(answer.client_data.as_str())?;
        let data = bytes(answer.authenticator_data.as_str())?;
        let signature = bytes(answer.signature.as_str())?;
        let number = crate::webauthn::client_data(&client, "webauthn.get", &web.origin);
        let number = number.ok_or(PASSKEY)?;
        let said = crate::webauthn::authenticator(&data, &web.site).ok_or(PASSKEY)?;
        let mut signed = data.clone();
        signed.extend(sha256(&client));
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, &public)
            .verify(&signed, &signature)
            .map_err(|_| PASSKEY)?;
        // A counter that was above 0 and does not rise tells of a copy. One that is 0 and was
        // always 0 is that of a passkey without a counter.
        let count = i64::from(said.counter);
        if count <= counted && (counted != 0 || count != 0) {
            let number = self.secrets.hash("challenge", &[number.as_bytes()]);
            self.end_copied(ctx, id, (credential, party), number)
                .await?;
            return Err(PASSKEY);
        }
        signed.extend(signature);
        Ok(Shown {
            party,
            way: IdentityWay::Key,
            evidence: signed,
            uses: Uses::Passkey {
                id: credential.to_owned(),
                number: self.secrets.hash("challenge", &[number.as_bytes()]),
                counter: i64::from(said.counter),
            },
        })
    }

    /// Ends the passkey whose counter tells of a copy. Only an answer to the number of this
    /// sign-in ends it, so that an old answer that was read on the way ends nothing.
    async fn end_copied(
        &self,
        ctx: &mut Context,
        id: RowId,
        (passkey, person): (&str, RowId),
        number: [u8; 32],
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "identity.web_session",
            "end_copied 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.CompleteSignIn"), |tx| {
            Box::pin(async move {
                tx.lock::<LockAccess>(&[person]).await?;
                if tx
                    .optional::<TakeChallenge>((&number[..], id))
                    .await?
                    .is_some()
                {
                    tx.run::<EndPasskey>((passkey, person)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Uses up the proof and makes the sign-in the session, both or neither.
    async fn enter(
        &self,
        ctx: &mut Context,
        id: RowId,
        thumbprint: &str,
        shown: Shown,
    ) -> Result<(Instant, Instant, Instant), Fault> {
        let seconds = i32::try_from(self.settings.web_session_seconds).unwrap_or(0);
        self.boundaries.step_boundary(Boundary::new(
            "identity.web_session",
            "enter 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.CompleteSignIn"), |tx| {
            let shown = &shown;
            Box::pin(async move {
                let person = shown.party;
                tx.lock::<LockAccess>(&[person]).await?;
                may_enter(tx, person).await?;
                tx.lock::<LockSession>(&[id]).await?;
                match &shown.uses {
                    Uses::Bank => {}
                    Uses::Passkey {
                        id: passkey,
                        number,
                        counter,
                    } => {
                        let taken = tx.optional::<TakeChallenge>((&number[..], id)).await?;
                        taken.ok_or(PASSKEY)?;
                        let values = (passkey.as_str(), person, *counter);
                        tx.optional::<UsePasskey>(values).await?.ok_or(PASSKEY)?;
                    }
                    Uses::Yes { approval, copies } => {
                        let asked = tx.optional::<ApprovalById>((*approval,)).await?;
                        if !asked.is_some_and(|asked| asked.10 == "granted" && !asked.9) {
                            return Err(FAILED);
                        }
                        tx.run::<AddState>((*approval, "used")).await?;
                        keep(tx, *approval, &shown.evidence, copies).await?;
                    }
                }
                let evidence = shown.evidence.as_slice();
                let values = (id, person, shown.way.code(), thumbprint, evidence, seconds);
                let row = tx.optional::<ActivateWeb>(values).await?;
                let (At(created), At(signed), At(expires)) = row.ok_or(FAILED)?;
                tell(tx).await?;
                Ok((created, signed, expires))
            })
        })
        .await
    }

    /// Whether this session is one of a browser, which has no phone.
    pub(crate) async fn of_browser(
        &self,
        ctx: &mut Context,
        session: SessionId,
    ) -> Result<bool, Fault> {
        let id = row(session.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { rx.optional::<FindSession>((id,)).await.map_err(Fault::from) },
                )
            })
            .await?;
        Ok(found.is_some_and(|found| matches!(found.3.as_str(), "web" | "external")))
    }

    /// Checks the session of a browser before it asks, or asks after, a confirmation.
    pub(crate) async fn browser_standing(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        operation: &'static str,
    ) -> Result<(), Fault> {
        let who = (Some(asking.party), Some(asking.key.as_str()));
        self.may_give(ctx, who, Gives::Access).await?;
        let idle = i32::try_from(self.settings.web_idle_seconds).unwrap_or(0);
        self.boundaries.step_boundary(Boundary::new(
            "identity.web_session",
            "browser_standing 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            Box::pin(async move { own_browser(tx, asking, (Need::Use, idle)).await })
        })
        .await??;
        Ok(())
    }

    /// The next token of a browser, while its session is not idle and not over (`IDN-092`).
    pub(crate) async fn next_web_token(
        &self,
        ctx: &mut Context,
        asking: &Asking,
    ) -> Result<IdentityToken, Fault> {
        let operation = "identity.RenewToken";
        let who = (Some(asking.party), Some(asking.key.as_str()));
        self.may_give(ctx, who, Gives::Access).await?;
        let idle = i32::try_from(self.settings.web_idle_seconds).unwrap_or(0);
        self.boundaries.step_boundary(Boundary::new(
            "identity.web_session",
            "next_web_token 1",
            Moment::BeforeChange,
        ));
        let held = ctx
            .transaction_boxed(Cause::operation(operation), |tx| {
                Box::pin(async move { own_browser(tx, asking, (Need::Token, idle)).await })
            })
            .await??;
        let at = self.clock.now();
        let claims = TokenClaims {
            session: asking.session,
            party: asking.party,
            device: None,
            key: held.key,
            way: held.way,
            channel: IdentityChannel::Business,
            at,
            until: Some(held.ends),
            role: held.role,
            acting_for: None,
        };
        let token = self.signed_token(ctx, &claims, Pace::Renewal).await?;
        self.may_hand_out(ctx, &claims, Gives::Access).await?;
        let id = row(asking.session.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.web_session",
            "next_web_token 2",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            Box::pin(async move {
                let held = own_browser(tx, asking, (Need::Token, idle)).await?;
                if held.is_ok() {
                    tx.run::<NoteToken>((id,)).await?;
                }
                Ok::<_, Fault>(held.map(drop))
            })
        })
        .await??;
        Ok(IdentityToken {
            token,
            expires_at: token_end(at)?.min(held.ends),
        })
    }

    pub(crate) async fn leave_web(&self, ctx: &mut Context, asking: &Asking) -> Result<(), Fault> {
        let idle = i32::try_from(self.settings.web_idle_seconds).unwrap_or(0);
        let id = row(asking.session.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.web_session",
            "leave_web 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.SignOut"), |tx| {
            Box::pin(async move {
                let verdict = own_browser(tx, asking, (Need::Use, idle)).await?;
                if verdict.is_ok() {
                    tx.run::<EndSessions>((&[id], "signed_out")).await?;
                    tell(tx).await?;
                }
                Ok::<_, Fault>(verdict.map(drop))
            })
        })
        .await??;
        Ok(())
    }
}

/// The evidence of the approval that opened this session.
async fn keep(
    tx: &mut Tx<'_>,
    approval: RowId,
    evidence: &[u8],
    (kept, watched): &(Vec<u8>, Vec<u8>),
) -> Result<(), Fault> {
    let hash = sha256(evidence);
    let key = uuid(&hash).ok_or_else(Fault::damaged)?;
    let operation = "identity.CompleteSignIn";
    let values = (
        approval,
        operation,
        key.as_str(),
        None,
        vec![IdentityMethod::ApprovalKey.code().to_owned()],
        "approve",
        hash.as_slice(),
        kept.as_slice(),
        watched.as_slice(),
    );
    tx.run::<AddEvidence>(values).await?;
    Ok(())
}

struct Held {
    key: String,
    way: IdentityWay,
    role: IdentityRole,
    ends: Instant,
}

/// The session of a browser as it stands, locked. An idle one ends: a browser has no unlock.
async fn own_browser(
    tx: &mut Tx<'_>,
    asking: &Asking,
    (need, idle): (Need, i32),
) -> Result<Result<Held, IdentityError>, Fault> {
    let id = row(asking.session.to_bytes());
    let person = row(asking.party.to_bytes());
    let access = tx.lock::<LockAccess>(&[person]).await?;
    tx.lock::<LockDevice>(&[]).await?;
    tx.lock::<LockSession>(&[id]).await?;
    let found = tx.optional::<OwnSession>((id, idle)).await?;
    let Some((party, device, key, state, reason, way, role, _, live, fresh)) = found else {
        return Ok(Err(IdentityError::DeviceNotTrusted));
    };
    if state == "ended" {
        return Ok(Err(ended(reason.as_deref())?));
    }
    let key = key.ok_or_else(Fault::damaged)?;
    let shown = proofs::Hash::read(&key).map_err(|_| Fault::damaged())?;
    if party != Some(person) || device.is_some() || hex(shown.as_bytes()) != asking.key {
        tx.run::<EndSessions>((&[id], "risk")).await?;
        tell(tx).await?;
        return Ok(Err(IdentityError::DeviceNotTrusted));
    }
    let access = access.first().map(|(state,)| state.as_str());
    let open = access == Some("open") || (need != Need::Token && access == Some("read_only"));
    if !open {
        return Ok(Err(IdentityError::AccessBlocked));
    }
    if !live || !fresh {
        tx.run::<EndSessions>((&[id], "expired")).await?;
        tell(tx).await?;
        return Ok(Err(ended(Some("expired"))?));
    }
    let ends = tx.optional::<FindSession>((id,)).await?;
    Ok(Ok(Held {
        key,
        way: way
            .as_deref()
            .and_then(IdentityWay::of)
            .ok_or_else(Fault::damaged)?,
        role: IdentityRole::of(&role).ok_or_else(Fault::damaged)?,
        ends: ends.ok_or_else(Fault::damaged)?.5.0,
    }))
}

fn browser_session(
    session: SessionId,
    party: PartyId,
    way: IdentityWay,
    (created_at, signed_in, expires_at): (Instant, Instant, Instant),
    token: kit_contract::SessionToken,
    token_ends: Instant,
) -> CompleteSignInResponse {
    CompleteSignInResponse {
        session: IdentitySession {
            id: session,
            party_id: Some(party),
            device_id: None,
            channel: IdentityChannel::Business,
            path: IdentityPath::Web,
            state: IdentitySessionState::Active,
            end_reason: None,
            way: Some(way),
            role: Some(IdentityRole::Customer),
            acting_for: None,
            browser: None,
            place: None,
            current: true,
            created_at,
            signed_in_at: Some(signed_in),
            last_token_at: Some(signed_in),
            expires_at,
            ended_at: None,
        },
        token: IdentityToken {
            token,
            expires_at: token_ends.min(expires_at),
        },
        roles: vec![IdentityRoleChoice {
            role: IdentityRole::Customer,
            acting_for: None,
        }],
    }
}
