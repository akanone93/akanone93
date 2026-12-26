// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The bank's own sign-in in a browser (`IDN-035`, `IDN-036`): authorisation code flow with
//! PKCE. A failure is `WLT-1386`, a person without a link `WLT-1387`, and such a sign-in is
//! finished in no other way. PIN, keys, approvals, sessions and recovery stay here.

use core::time::Duration;

use kit_contract::{Hash, PersonalText, Token, WebAddress};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::SessionId;
use proofs::{PersonKey, Word};

use crate::id_token::Bank;
use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::{AddExternal, AddExternalSession, AddWeb, CountAttempt, FindExternal};
use crate::queries::{LinkedPerson, NameExternal, TakeExternalCode};
use crate::secrets::{base64, same, url64};
use crate::verify::sha256;
use crate::{AddProofResponse, IdentityError, IdentityExternalAnswer, IdentityExternalStart};
use crate::{IdentityProgress, StartSignInResponse};

const FAILED: Fault = Fault::Refused(IdentityError::ExternalSignInFailed);

/// A bank that has not answered by then has not answered.
const PATIENCE: Duration = Duration::from_secs(5);

/// A value of the query of an address.
fn encoded(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push_str(&crate::secrets::hex(&[byte]).to_ascii_uppercase());
        }
    }
    out
}

/// What the sign-in has stored about its way to the bank.
struct Asked {
    state: Vec<u8>,
    nonce: Vec<u8>,
    challenge: String,
    party: Option<RowId>,
    evidence: Option<Vec<u8>>,
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    fn bank(&self) -> Result<&Bank, Fault> {
        self.trust.bank.as_ref().ok_or(FAILED)
    }

    fn hashed(&self, label: &str, value: &str) -> [u8; 32] {
        self.secrets.hash(label, &[value.as_bytes()])
    }

    /// What `identity.external_link` keeps of a subject of the bank: a keyed hash.
    pub fn external_subject(&self, subject: &str) -> [u8; 32] {
        self.hashed("bank-subject", subject)
    }

    /// 16 random bytes as a word of an address.
    fn word(&self) -> Result<String, Fault> {
        let mut bytes = [0_u8; 16];
        self.random.fill(&mut bytes);
        url64(&bytes).ok_or_else(Fault::damaged)
    }

    /// `identity.StartSignIn` at the bank. Built for a browser, whose key the session is bound
    /// to; the app has no way to finish yet.
    pub(crate) async fn open_external(
        &self,
        tx: &mut Tx<'_>,
        session: SessionId,
        start: &IdentityExternalStart,
        network: Option<&Hash>,
    ) -> Result<StartSignInResponse, Fault> {
        let bank = self.bank()?;
        let public = start.public_key.as_ref().ok_or(FAILED)?;
        let public = base64(public.as_str()).ok_or(Fault::invalid("public_key"))?;
        let key = PersonKey::new(&public).map_err(|_| Fault::invalid("public_key"))?;
        let thumbprint = Word::write(&key.thumbprint());
        let challenge = start.code_challenge.as_str();
        if challenge.len() != 43 {
            return Err(Fault::invalid("code_challenge"));
        }
        let pace = self.hashed("browser", &thumbprint);
        let counted = tx.optional::<CountAttempt>(("address", &pace[..])).await?;
        let counted = counted.map_or(i32::MAX, |(count,)| count);
        crate::codes::within(counted, self.settings.phone_attempts)?;
        self.address_attempt(tx, network).await?;
        let (state, nonce) = (self.word()?, self.word()?);
        let id = row(session.to_bytes());
        let seconds = i32::try_from(self.settings.sign_in_seconds).unwrap_or(0);
        let added = tx.optional::<AddExternalSession>((id, seconds)).await?;
        let (At(expires_at),) = added.ok_or_else(Fault::damaged)?;
        // The key of the browser is kept as for a code; no code is made that could be scanned.
        let unused = self.hashed("web-code", &self.word()?);
        let values = (id, public.as_slice(), thumbprint.as_str(), &unused[..], 0);
        let added = tx.optional::<AddWeb>(values).await?;
        added.ok_or_else(Fault::damaged)?;
        let state_hash = self.hashed("bank-state", &state);
        let nonce_hash = self.hashed("bank-nonce", &nonce);
        let values = (id, &state_hash[..], &nonce_hash[..], challenge);
        tx.run::<AddExternal>(values).await?;
        let address = format!(
            "{}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={state}\
             &nonce={nonce}&code_challenge={}&code_challenge_method=S256",
            bank.authorize,
            encoded(&bank.client_id),
            encoded(&bank.redirect),
            encoded(&bank.scope),
            encoded(challenge),
        );
        Ok(StartSignInResponse {
            session_id: session,
            expires_at,
            web_code: None,
            web_code_expires_at: None,
            external_address: Some(WebAddress::parse(&address).map_err(|_| Fault::damaged())?),
        })
    }

    async fn asked_of(&self, ctx: &mut Context, session: SessionId) -> Result<Asked, Fault> {
        let id = row(session.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.optional::<FindExternal>((id,))
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        let (state, nonce, challenge, party, evidence) = found.ok_or(FAILED)?;
        Ok(Asked {
            state,
            nonce,
            challenge,
            party,
            evidence,
        })
    }

    /// The person whom the bank has named for this sign-in, and the hash of its token.
    pub(crate) async fn named_by_bank(
        &self,
        ctx: &mut Context,
        session: SessionId,
    ) -> Result<(RowId, Vec<u8>), Fault> {
        let asked = self.asked_of(ctx, session).await?;
        asked.party.zip(asked.evidence).ok_or(FAILED)
    }

    /// `identity.AddProof` with what the bank sent back. The state and the value of PKCE are
    /// checked first; then the code is used up, whatever comes of it.
    pub(crate) async fn enter_external(
        &self,
        ctx: &mut Context,
        session: SessionId,
        answer: &IdentityExternalAnswer,
    ) -> Result<AddProofResponse, Fault> {
        let bank = self.bank()?;
        let found = self.find(ctx, session).await.map_err(|_| FAILED)?;
        if found.path != "external" {
            return Err(FAILED);
        }
        let asked = self.asked_of(ctx, session).await?;
        let state = self.hashed("bank-state", answer.state.as_str());
        let verifier = answer.code_verifier.as_str();
        let challenge = url64(&sha256(verifier.as_bytes())).ok_or_else(Fault::damaged)?;
        let long = (43..=128).contains(&verifier.len());
        if !long || !same(&state, &asked.state) || challenge != asked.challenge {
            return Err(FAILED);
        }
        self.take_code(ctx, session, &answer.code).await?;
        let token = self.outside.bank_token(answer.code.as_str(), verifier);
        let token = tokio::time::timeout(PATIENCE, token).await.ok().flatten();
        let token: PersonalText = token.ok_or(FAILED)?;
        let token = token.reveal_for(&Reading).as_str();
        let now = self.clock.now().unix_millis() / 1000;
        let subject = bank.subject(token, now, |nonce| {
            same(&self.hashed("bank-nonce", nonce), &asked.nonce)
        });
        let subject = subject.ok_or(FAILED)?;
        self.name_person(ctx, session, (&subject, token)).await?;
        Ok(AddProofResponse {
            progress: IdentityProgress {
                session_id: session,
                proofs: Vec::new(),
                sets: Vec::new(),
                person_code: None,
                web_number: None,
                expires_at: found.expires_at,
            },
        })
    }

    async fn take_code(
        &self,
        ctx: &mut Context,
        session: SessionId,
        code: &Token,
    ) -> Result<(), Fault> {
        let id = row(session.to_bytes());
        let hash = self.hashed("bank-code", code.as_str());
        self.boundaries.step_boundary(Boundary::new(
            "identity.external",
            "take_code 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.AddProof"), |tx| {
            let hash = &hash[..];
            Box::pin(async move {
                let taken = tx.optional::<TakeExternalCode>((hash, id)).await?;
                taken.map(drop).ok_or(FAILED)
            })
        })
        .await
    }

    async fn name_person(
        &self,
        ctx: &mut Context,
        session: SessionId,
        (subject, token): (&str, &str),
    ) -> Result<(), Fault> {
        let issuer = self.bank()?.issuer.as_str();
        let subject = self.external_subject(subject);
        let id = row(session.to_bytes());
        let evidence = sha256(token.as_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.external",
            "name_person 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.AddProof"), |tx| {
            let (subject, evidence) = (&subject[..], &evidence[..]);
            Box::pin(async move {
                let linked = tx.optional::<LinkedPerson>((issuer, subject)).await?;
                let (party,) = linked.ok_or(IdentityError::ExternalNotLinked)?;
                let values = (id, party, subject, evidence);
                let named = tx.optional::<NameExternal>(values).await?;
                named.map(drop).ok_or(FAILED)
            })
        })
        .await
    }
}

struct Reading;

impl kit_class::Purpose for Reading {
    fn name(&self) -> &'static str {
        "identity.external_sign_in"
    }
}
