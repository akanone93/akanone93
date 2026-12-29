// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The end of a sign-in: the confirmation of the phone, the PIN service, `risk`, and the change
//! of the sign-in into a session with its first token.

use core::time::Duration;
use kit_flow::{Boundaries, Boundary, Moment};

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_contract::{
    Admitted, Base64, Call, Halt, Module, NoStore, Principal, SessionToken, Token, UuidText,
};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_ids::{DeviceId, Instant, PartyId, SessionId};
use pin::{CheckPinRequest, PinApi, PinEnvelope, PinMaker, PinPhone, PinPurpose};
use proofs::{Binding, Channel, Enrolled, Entry, Reference, SignedBytes, Word};

use crate::confirm::{Sent, enrolled};
use crate::module::{Fault, Outside, SignIn, TokenClaims, row};
use crate::pace::Pace;
use crate::queries::{ActivateSession, AddSignal, EndedKey, FindDevice, LockAccess};
use crate::queries::{LockDevice, LockSession, UsableKeys, UseConfirmation};
use crate::risk::SigningIn;
use crate::secrets::{base64, hex};
use crate::stops::Gives;
use crate::tell::tell;
use crate::{CompleteSignInRequest, CompleteSignInResponse, IdentityChannel, IdentityConfirmation};
use crate::{IdentityError, IdentityPath, IdentityRole, IdentityRoleChoice, IdentitySealedPin};
use crate::{IdentitySession, IdentitySessionState, IdentityToken, IdentityWay, op};

/// How long a token lives (`IDN-050`).
const TOKEN_LIFE: Duration = Duration::from_mins(5);

/// What was confirmed on a known phone.
pub(crate) struct Confirmed {
    pub(crate) party: PartyId,
    pub(crate) device: DeviceId,
    pub(crate) key: String,
    pub(crate) way: IdentityWay,
    pub(crate) evidence: Vec<u8>,
    /// Keyed hash of the confirmed content, which counts once.
    pub(crate) used: [u8; 32],
}

const WRONG: Fault = Fault::Refused(IdentityError::ProofInvalid);

impl<P: PinApi<Store = NoStore>, O: Outside> SignIn<P, O> {
    /// `identity.CompleteSignIn` on a trusted phone. A sign-in that began with a phone number
    /// gets no token and learns which proofs are missing; no PIN is compared for it.
    ///
    /// # Errors
    /// `WLT-1376` for a phone that is not trusted yet, `WLT-1365` for a confirmation that does
    /// not hold, those of the PIN service, and those of a blocked access or phone.
    pub async fn complete_sign_in(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CompleteSignIn>,
        request: CompleteSignInRequest,
    ) -> Result<CompleteSignInResponse, Halt<IdentityError>> {
        let session = request.session_id;
        let browser = admitted.principal().browser_key();
        self.finish(ctx, (admitted.deadline(), browser), &request)
            .await
            .map_err(|fault| fault.halt(session))
    }

    async fn finish(
        &self,
        ctx: &mut Context,
        (deadline, browser): (Instant, Option<&kit_contract::Hash>),
        request: &CompleteSignInRequest,
    ) -> Result<CompleteSignInResponse, Fault> {
        let session = request.session_id;
        let found = self.find(ctx, session).await?;
        if matches!(found.path.as_str(), "web" | "external") {
            let external = found.path == "external";
            return self
                .finish_web(ctx, request, (found.expires_at, external), browser)
                .await;
        }
        if request.passkey.is_some() {
            return Err(IdentityError::PasskeyInvalid.into());
        }
        if found.path != "known_device" {
            return self.finish_new(ctx, deadline, request, found).await;
        }
        if request.replaced_device_id.is_some() {
            return Err(Fault::invalid("replaced_device_id"));
        }
        let confirmation = request.confirmation.as_ref();
        let confirmation = confirmation.ok_or(Fault::invalid("confirmation"))?;
        let phone = self.phone(ctx, (found.party, found.device)).await?;
        let binding = Binding {
            reference: Reference::read(&session.to_string()).map_err(|_| Fault::damaged())?,
            until: u64::try_from(found.expires_at.unix_millis())
                .ok()
                .and_then(|millis| proofs::Instant::from_millis(millis).ok())
                .ok_or_else(Fault::damaged)?,
        };
        let of = (session, &binding, "identity.CompleteSignIn");
        let confirmed = self
            .confirmed(ctx, deadline, of, (&phone, confirmation))
            .await;
        let confirmed = match confirmed {
            Ok(confirmed) => confirmed,
            Err(fault) => {
                failed(&self.boundaries, ctx, session, &phone, &fault).await?;
                return Err(fault);
            }
        };
        let signing = SigningIn {
            session,
            party: confirmed.party,
            device: Some(confirmed.device),
            channel: IdentityChannel::App,
            way: confirmed.way,
        };
        self.sign_in_allowed(ctx, signing).await?;
        let claims = TokenClaims {
            session,
            party: confirmed.party,
            device: Some(confirmed.device),
            key: confirmed.key.clone(),
            way: confirmed.way,
            channel: IdentityChannel::App,
            until: None,
            at: self.clock.now(),
            role: crate::IdentityRole::Customer,
            acting_for: None,
        };
        // The token is made before the session, so that nothing is left half done without it.
        let token = self.signed_token(ctx, &claims, Pace::SignIn).await?;
        self.may_hand_out(ctx, &claims, Gives::Access).await?;
        let times = self.activate(ctx, session, &confirmed).await?;
        answer(
            (session, IdentityPath::KnownDevice),
            &confirmed,
            token,
            (claims.at, times),
        )
    }

    /// The keys of a phone that may sign in now. Asked before anything else is compared.
    pub(crate) async fn phone(
        &self,
        ctx: &mut Context,
        of: (Option<RowId>, Option<RowId>),
    ) -> Result<Phone, Fault> {
        let not_trusted = || Fault::Refused(IdentityError::DeviceNotTrusted);
        let (Some(party), Some(id)) = of else {
            return Err(not_trusted());
        };
        let party = PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::damaged())?;
        let device = DeviceId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged())?;
        let (state, keys) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let state = rx.optional::<FindDevice>((id,)).await?;
                    Ok::<_, Fault>((state, rx.all::<UsableKeys>((id,)).await?))
                })
            })
            .await?;
        match state.as_ref().map(|(_, state)| state.as_str()) {
            Some("trusted" | "limited") => {}
            Some("blocked") => return Err(IdentityError::DeviceBlocked.into()),
            _ => return Err(not_trusted()),
        }
        let person = enrolled(&party.to_string(), &keys)?;
        let key = keys.into_iter().find(|(kind, ..)| kind == "phone");
        let (_, public, thumbprint) = key.ok_or_else(not_trusted)?;
        Ok(Phone {
            party,
            device,
            person,
            public,
            thumbprint,
        })
    }

    pub(crate) async fn confirmed(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        (session, binding, operation): (SessionId, &Binding, &'static str),
        (phone, confirmation): (&Phone, &IdentityConfirmation),
    ) -> Result<Confirmed, Fault> {
        let sent = match confirmation {
            IdentityConfirmation::Evidence(evidence) => {
                let bytes = base64(evidence.as_str()).ok_or(WRONG)?;
                let sent = Sent::read(&bytes)?;
                // The PIN comes sealed and is checked by the PIN service, never as a statement
                // that the phone brings.
                if sent.pin_proof.is_some() {
                    return Err(WRONG);
                }
                self.still_the_same_finger(ctx, &sent, phone).await?;
                sent
            }
            IdentityConfirmation::SealedPin(sealed) => {
                let content = proofs::content(&Entry::SignIn, binding, Channel::App);
                let case = Case {
                    content: content.map_err(|_| WRONG)?,
                    purpose: PinPurpose::SignIn,
                    proofs: Vec::new(),
                    recovery: None,
                };
                self.with_pin(
                    ctx,
                    deadline,
                    (session.to_bytes(), operation),
                    case,
                    (phone, sealed),
                )
                .await?
            }
        };
        if sent.device.as_str() != phone.device.to_string() {
            return Err(WRONG);
        }
        let now = self.now()?;
        sent.check(Entry::SignIn, binding, (&phone.person, &self.trust, now))?;
        let way = if sent.pin_proof.is_some() {
            IdentityWay::Pin
        } else {
            IdentityWay::Device
        };
        Ok(Confirmed {
            party: phone.party,
            device: phone.device,
            key: phone.thumbprint.clone(),
            way,
            evidence: sent.write().ok_or_else(Fault::damaged)?,
            used: self.secrets.hash("confirmed", &[sent.content.as_bytes()]),
        })
    }

    /// A signature with an approval key that has ended tells that the fingers changed.
    async fn still_the_same_finger(
        &self,
        ctx: &mut Context,
        sent: &Sent,
        phone: &Phone,
    ) -> Result<(), Fault> {
        let thumbprint = proofs::Word::write(&sent.key);
        let id = row(phone.device.to_bytes());
        let text = thumbprint.as_str();
        let ended = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.optional::<EndedKey>((text, id))
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        match ended {
            Some((kind,)) if kind == "approval" => Err(IdentityError::BiometricsChanged.into()),
            _ => Ok(()),
        }
    }

    /// Asks the PIN service, after the signature of the phone key was checked: a stranger
    /// without the phone can neither try a PIN nor lock it.
    pub(crate) async fn with_pin(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        of: ([u8; 16], &'static str),
        case: Case,
        (phone, sealed): (&Phone, &IdentitySealedPin),
    ) -> Result<Sent, Fault> {
        let text = |value: &Base64| {
            let bytes = base64(value.as_str()).ok_or(WRONG)?;
            String::from_utf8(bytes).map_err(|_| WRONG)
        };
        let (content, shown) = (text(&sealed.content)?, text(&sealed.shown)?);
        case.content
            .compare(content.as_bytes())
            .map_err(|_| WRONG)?;
        let signature = sealed.signature.as_ref().ok_or(WRONG)?;
        let signature: [u8; 64] = base64(signature.as_str())
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(WRONG)?;
        let cell = proofs::CellId::read(&self.trust.cell.to_string()).map_err(|_| WRONG)?;
        let signed = SignedBytes::new(&cell, content.as_bytes(), shown.as_bytes());
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &phone.public)
            .verify(signed.as_bytes(), &signature)
            .map_err(|_| WRONG)?;
        let proof = self
            .check_pin(ctx, deadline, of, case, (phone, sealed))
            .await?;
        Ok(Sent {
            content,
            shown,
            challenge: Some(signed.challenge()),
            signature: proofs::PhoneSignature::from(signature),
            key: proofs::Hash::read(&phone.thumbprint).map_err(|_| Fault::damaged())?,
            device: proofs::Text::read(&phone.device.to_string()).map_err(|_| WRONG)?,
            pin_proof: Some(proof),
        })
    }

    pub(crate) async fn check_pin(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        (id, operation): ([u8; 16], &'static str),
        case: Case,
        (phone, sealed): (&Phone, &IdentitySealedPin),
    ) -> Result<String, Fault> {
        let Case {
            purpose,
            proofs,
            recovery,
            ..
        } = case;
        let caller = Principal::module(self.trust.cell, Module::Identity, operation)
            .ok_or_else(Fault::damaged)?;
        // The same envelope of the same sign-in gets the stored answer of the PIN service.
        let envelope = sealed.envelope.as_str().as_bytes();
        let key = uuid(&self.secrets.hash("pin", &[&id, envelope])).ok_or_else(Fault::damaged)?;
        let call = Call::new(caller, deadline).with_key(key);
        let admitted = Admitted::<pin::op::CheckPin>::check(&call)?;
        let request = CheckPinRequest {
            party_id: phone.party,
            purpose,
            maker: PinMaker::Phone(PinPhone {
                device_id: phone.device,
                phone_key: Token::parse(&phone.thumbprint).map_err(|_| Fault::damaged())?,
            }),
            envelope: PinEnvelope {
                envelope: sealed.envelope.clone(),
                content: sealed.content.clone(),
                shown: sealed.shown.clone(),
            },
            approval_id: recovery,
            proofs,
        };
        let answer = match self.pin.check_pin(&mut (), &admitted, request).await {
            Ok(answer) => answer,
            Err(halt) => {
                let halted = halt.pass();
                let of = (phone.party, Some(phone.device));
                let envelope = sealed.envelope.as_str();
                self.pin_refused(ctx, of, envelope, &halted).await?;
                return Err(Fault::Below(halted));
            }
        };
        let proof = base64(answer.pin_proof.as_str()).ok_or(WRONG)?;
        String::from_utf8(proof).map_err(|_| WRONG)
    }

    /// Turns the sign-in into a session, once, with access and phone held still.
    async fn activate(
        &self,
        ctx: &mut Context,
        session: SessionId,
        confirmed: &Confirmed,
    ) -> Result<(Instant, Instant, Instant), Fault> {
        let id = row(session.to_bytes());
        let person = row(confirmed.party.to_bytes());
        let phone = row(confirmed.device.to_bytes());
        let seconds = self.session_seconds();
        self.boundaries.step_boundary(Boundary::new(
            "identity.complete",
            "activate 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.CompleteSignIn"), |tx| {
            Box::pin(async move {
                let access = tx.lock::<LockAccess>(&[person]).await?;
                if !matches!(access.first(), Some((state,)) if state == "open" || state == "read_only")
                {
                    return Err(Fault::Refused(IdentityError::AccessBlocked));
                }
                let device = tx.lock::<LockDevice>(&[phone]).await?;
                if !matches!(device.first(), Some((_, state))
                    if state == "trusted" || state == "limited")
                {
                    return Err(Fault::Refused(IdentityError::DeviceNotTrusted));
                }
                tx.lock::<LockSession>(&[id]).await?;
                let times = become_active(tx, id, confirmed, seconds).await?;
                tell(tx).await?;
                Ok(times)
            })
        })
        .await
    }

    pub(crate) fn session_seconds(&self) -> i32 {
        i32::try_from(self.settings.session_seconds).unwrap_or(0)
    }
}

/// The confirmation is used up and the sign-in becomes the session, both or neither.
pub(crate) async fn become_active(
    tx: &mut Tx<'_>,
    id: RowId,
    confirmed: &Confirmed,
    seconds: i32,
) -> Result<(Instant, Instant, Instant), Fault> {
    let used = &confirmed.used[..];
    tx.optional::<UseConfirmation>((used, id))
        .await?
        .ok_or(WRONG)?;
    let (key, evidence) = (confirmed.key.as_str(), confirmed.evidence.as_slice());
    let values = (id, confirmed.way.code(), key, evidence, seconds);
    let row = tx.optional::<ActivateSession>(values).await?;
    let (At(created), At(signed_in), At(expires)) =
        row.ok_or(Fault::Refused(IdentityError::SignInFailed))?;
    Ok((created, signed_in, expires))
}

/// Notes a sign-in that was refused after a proof was tried.
pub(crate) async fn failed(
    bounds: &Boundaries,
    ctx: &mut Context,
    session: SessionId,
    phone: &Phone,
    fault: &Fault,
) -> Result<(), Fault> {
    // Only refusals of the proof itself; an outage is not a failed sign-in.
    let code = match fault {
        Fault::Refused(IdentityError::ProofInvalid) => "WLT-1365",
        Fault::Refused(IdentityError::BiometricsChanged) => "WLT-1360",
        Fault::Below(_) => "WLT-1350",
        _ => return Ok(()),
    };
    let id = row(session.to_bytes());
    let (person, device) = (
        row(phone.party.to_bytes()),
        Some(row(phone.device.to_bytes())),
    );
    bounds.step_boundary(Boundary::new(
        "identity.complete",
        "failed 1",
        Moment::BeforeChange,
    ));
    ctx.transaction_boxed(Cause::operation("identity.CompleteSignIn"), |tx| {
        Box::pin(async move {
            // The phone of a new sign-in is not yet one of the person.
            let values = ("sign_in_failed", person, Some(id), device, Some(code));
            tx.run::<AddSignal>(values).await?;
            tell(tx).await
        })
    })
    .await
}

/// A trusted phone with what its confirmation is checked against.
pub(crate) struct Phone {
    pub(crate) party: PartyId,
    pub(crate) device: DeviceId,
    pub(crate) person: Enrolled,
    pub(crate) public: Vec<u8>,
    pub(crate) thumbprint: String,
}

/// What the PIN service is asked about: the content, its purpose and the other proofs.
pub(crate) struct Case {
    pub(crate) content: proofs::Content,
    pub(crate) purpose: PinPurpose,
    pub(crate) proofs: Vec<pin::PinProof>,
    /// The recovery to which the proofs belong.
    pub(crate) recovery: Option<kit_ids::ApprovalId>,
}

/// The end of a token that is made at this time.
pub(crate) fn token_end(at: Instant) -> Result<Instant, Fault> {
    i64::try_from(TOKEN_LIFE.as_millis())
        .ok()
        .and_then(|life| at.unix_millis().checked_add(life))
        .and_then(|millis| Instant::from_unix_millis(millis).ok())
        .ok_or_else(Fault::damaged)
}

pub(crate) fn uuid(hash: &[u8; 32]) -> Option<UuidText> {
    let hex = hex(hash.get(..16)?);
    let part = |from: usize, to: usize| hex.get(from..to);
    let text = format!(
        "{}-{}-{}-{}-{}",
        part(0, 8)?,
        part(8, 12)?,
        part(12, 16)?,
        part(16, 20)?,
        part(20, 32)?
    );
    UuidText::parse(&text).ok()
}

pub(crate) fn answer(
    (session, path): (SessionId, IdentityPath),
    confirmed: &Confirmed,
    token: SessionToken,
    (at, (created_at, signed_in, expires_at)): (Instant, (Instant, Instant, Instant)),
) -> Result<CompleteSignInResponse, Fault> {
    let until = token_end(at)?;
    Ok(CompleteSignInResponse {
        session: IdentitySession {
            id: session,
            party_id: Some(confirmed.party),
            device_id: Some(confirmed.device),
            channel: IdentityChannel::App,
            path,
            state: IdentitySessionState::Active,
            end_reason: None,
            way: Some(confirmed.way),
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
            expires_at: until,
        },
        roles: vec![IdentityRoleChoice {
            role: IdentityRole::Customer,
            acting_for: None,
        }],
    })
}
