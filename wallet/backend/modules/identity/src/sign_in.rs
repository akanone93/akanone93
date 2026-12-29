// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The beginning of a sign-in and the proofs that are handed in (identity.md §4.5, §4.6).

use kit_contract::{Admitted, Halt, Hash, PersonalText, Refusal};
use kit_db::{At, Context, RowId, Tx};
use kit_ids::{DeviceId, Instant, SessionId};

use crate::IdentityProofSource;
use crate::codes::digits;
use crate::limits::attempt;
use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::{AddSession, FindDevice, FindSession, PassedProofs};
use crate::sets::open_sets;
use crate::{AddProofRequest, AddProofResponse, IdentityError, IdentityProgress, IdentityProof};
use crate::{IdentityProofKind, IdentityProofResult, IdentityProofSet, IdentityProofState};
use crate::{IdentitySignInStart, StartSignInRequest, StartSignInResponse, op};

/// A sign-in as it stands.
pub(crate) struct Found {
    pub(crate) path: String,
    pub(crate) party: Option<RowId>,
    pub(crate) device: Option<RowId>,
    pub(crate) expires_at: Instant,
}

/// The columns of a new sign-in that depend on how it begins.
struct Begin {
    path: &'static str,
    party: Option<RowId>,
    device: Option<RowId>,
    sealed: Option<Vec<u8>>,
}

/// A phone number as `+` and 8 to 15 digits.
pub(crate) fn is_number(phone: &PersonalText) -> bool {
    digits(phone).strip_prefix('+').is_some_and(|rest| {
        (8..=15).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_digit())
    })
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.StartSignIn`. The answer is the same for every phone and every number.
    ///
    /// # Errors
    /// `WLT-0009` beyond the limit of the phone or number; the browser and the bank's own
    /// sign-in are refused.
    pub async fn start_sign_in(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StartSignIn>,
        request: StartSignInRequest,
    ) -> Result<StartSignInResponse, Refusal<IdentityError>> {
        let network = admitted.network();
        let opened = self.open(tx, &request.start, network).await;
        opened.map_err(Fault::refusal)
    }

    async fn open(
        &self,
        tx: &mut Tx<'_>,
        start: &IdentitySignInStart,
        network: Option<&Hash>,
    ) -> Result<StartSignInResponse, Fault> {
        let session = SessionId::new(&*self.clock, &*self.random);
        let begin = match start {
            IdentitySignInStart::DeviceId(device) => self.on_phone(tx, *device, network).await?,
            IdentitySignInStart::Phone(phone) => {
                self.by_number(tx, session, phone, network).await?
            }
            IdentitySignInStart::Browser(start) => {
                let key = start.public_key.as_str();
                return self.open_web(tx, session, key, network).await;
            }
            IdentitySignInStart::External(start) => {
                return self.open_external(tx, session, start, network).await;
            }
        };
        let seconds = i32::try_from(self.settings.sign_in_seconds).unwrap_or(0);
        let values = (
            row(session.to_bytes()),
            begin.party,
            begin.device,
            begin.path,
            begin.sealed.as_deref(),
            seconds,
        );
        let added = tx.optional::<AddSession>(values).await?;
        let (At(expires_at),) = added.ok_or_else(Fault::damaged)?;
        Ok(StartSignInResponse {
            session_id: session,
            expires_at,
            web_code: None,
            web_code_expires_at: None,
            external_address: None,
        })
    }

    async fn on_phone(
        &self,
        tx: &mut Tx<'_>,
        device: DeviceId,
        network: Option<&Hash>,
    ) -> Result<Begin, Fault> {
        let id = row(device.to_bytes());
        let hash = self.secrets.hash("phone", &[id.as_bytes()]);
        let limit = self.settings.phone_attempts;
        attempt(tx, "phone", &hash, limit).await?;
        // An unknown phone gets a sign-in too, which can only be refused at its end.
        let found = tx.optional::<FindDevice>((id,)).await?;
        // A trusted phone goes on while the address or the cell is at its limit.
        let trusted = found
            .as_ref()
            .is_some_and(|(_, state)| matches!(state.as_str(), "trusted" | "limited"));
        let party = found.map(|(party, _)| party);
        if !trusted {
            self.address_attempt(tx, network).await?;
            self.cell_attempt(tx).await?;
        }
        Ok(Begin {
            path: "known_device",
            party,
            device: party.map(|_| id),
            sealed: None,
        })
    }

    async fn by_number(
        &self,
        tx: &mut Tx<'_>,
        session: SessionId,
        phone: &PersonalText,
        network: Option<&Hash>,
    ) -> Result<Begin, Fault> {
        if !is_number(phone) {
            return Err(Fault::invalid("phone"));
        }
        let hash = self.secrets.hash("number", &[digits(phone).as_bytes()]);
        attempt(tx, "number", &hash, self.settings.number_attempts).await?;
        self.address_attempt(tx, network).await?;
        self.cell_attempt(tx).await?;
        // Nobody is looked up here: known and unknown numbers cost the same.
        let sealed = self
            .secrets
            .seal(session.to_bytes(), digits(phone).as_bytes());
        Ok(Begin {
            path: "new_device",
            party: None,
            device: None,
            sealed: Some(sealed.ok_or_else(Fault::damaged)?),
        })
    }

    /// Attempts spread over many numbers and phones. Trusted phones are not counted, so that
    /// their sign-in goes on. Always counted after the number or phone: one order of locks.
    async fn cell_attempt(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        let usual = self.settings.cell_usual_attempts;
        let limit = usual.saturating_mul(self.settings.cell_attempt_factor);
        attempt(tx, "cell", &self.secrets.hash("cell", &[]), limit).await
    }

    /// `identity.AddProof`. Built for the code by SMS and the face check.
    ///
    /// # Errors
    /// `WLT-1361` for a wrong code, `WLT-1362` when the SIM forbids it, `WLT-1365` for a kind
    /// of proof that this sign-in cannot take.
    pub async fn add_proof(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddProof>,
        request: AddProofRequest,
    ) -> Result<AddProofResponse, Halt<IdentityError>>
    where
        P: pin::PinApi<Store = kit_contract::NoStore>,
    {
        let session = request.session_id;
        let done = async {
            if matches!(&request.proof, IdentityProof::Request(asked)
                if asked.source == IdentityProofSource::WebScan)
            {
                return self.web_progress(ctx, session).await;
            }
            if let IdentityProof::External(answer) = &request.proof {
                return self.enter_external(ctx, session, answer).await;
            }
            let way = match &request.proof {
                IdentityProof::SmsCode(_) => Some("sms_code"),
                IdentityProof::Face(_) => Some("face"),
                _ => None,
            };
            let forbidden = self.settings.factors_forbidden;
            if way.is_some_and(|way| !crate::factors::permits(forbidden, way)) {
                return Err(IdentityError::ProofInvalid.into());
            }
            let mut face = false;
            match &request.proof {
                IdentityProof::SmsCode(code) => {
                    self.enter_code(ctx, session, code.as_str()).await?;
                }
                IdentityProof::Face(check) => {
                    self.enter_face(ctx, session, check.check_ref.as_str())
                        .await?;
                    face = true;
                }
                IdentityProof::Request(asked) if asked.source == IdentityProofSource::InPerson => {
                    let code = self.person_code(ctx, session).await?;
                    let mut progress = self.progress(ctx, session).await?;
                    progress.progress.person_code = Some(code);
                    return Ok(progress);
                }
                _ => return Err(IdentityError::ProofInvalid.into()),
            }
            self.proof_for_recovery(ctx, (session, face), admitted.deadline())
                .await?;
            self.progress(ctx, session).await
        };
        done.await.map_err(|fault| fault.halt(session))
    }

    /// A sign-in that still runs.
    pub(crate) async fn find(&self, ctx: &mut Context, session: SessionId) -> Result<Found, Fault> {
        let id = row(session.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { rx.optional::<FindSession>((id,)).await.map_err(Fault::from) },
                )
            })
            .await?;
        match found {
            Some((state, party, device, path, _, At(expires_at), true)) if state == "starting" => {
                Ok(Found {
                    path,
                    party,
                    device,
                    expires_at,
                })
            }
            _ => Err(IdentityError::SignInFailed.into()),
        }
    }

    async fn progress(
        &self,
        ctx: &mut Context,
        session: SessionId,
    ) -> Result<AddProofResponse, Fault> {
        let given = given(ctx, session).await?;
        let kinds: Vec<IdentityProofKind> = given.iter().map(|(kind, _)| *kind).collect();
        let found = self.find(ctx, session).await?;
        let recovery = crate::recovery::of_session(ctx, session).await?;
        let ways = match recovery.filter(crate::recovery::Recovery::open) {
            Some(found) => {
                let sets = self.sets(ctx, found.id).await?;
                sets.into_iter().map(|set| set.missing).collect()
            }
            None => open_sets(&kinds, self.settings.factors_forbidden),
        };
        let proofs = given
            .into_iter()
            .map(|(kind, At(at))| IdentityProofResult {
                kind,
                state: IdentityProofState::Given,
                given_at: Some(at),
            })
            .collect();
        let sets = ways.into_iter().map(|missing| IdentityProofSet {
            missing,
            possible_at: None,
        });
        Ok(AddProofResponse {
            progress: IdentityProgress {
                session_id: session,
                proofs,
                sets: sets.collect(),
                person_code: None,
                web_number: None,
                expires_at: found.expires_at,
            },
        })
    }
}

/// The proofs of a sign-in that passed.
pub(crate) async fn given(
    ctx: &mut Context,
    session: SessionId,
) -> Result<Vec<(IdentityProofKind, At)>, Fault> {
    let id = row(session.to_bytes());
    let rows = ctx
        .read_boxed(|rx| {
            Box::pin(async move { rx.all::<PassedProofs>((id,)).await.map_err(Fault::from) })
        })
        .await?;
    let known = rows.into_iter().filter_map(|(kind, at)| {
        let kind = IdentityProofKind::of(&kind)?;
        Some((kind, at))
    });
    Ok(known.collect())
}
