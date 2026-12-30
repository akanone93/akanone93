// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of the pass of a request (`PRF-016`, `ARC-087`,
//! [proofs](../../../../docs/contracts/proofs.md) §2.4). Every part that works on a request
//! runs it itself, on the pass as the device made it.

use std::time::Duration;

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_contract::{Channel, Operation};
use kit_errors::GeneralError;
use kit_ids::{Instant, SessionId};
use proofs::{Expected, Keys, Object, PersonKey, Refusal, Statement, Value, Word as _};

use crate::b64;
use crate::passed::{Passed, Token, hex};
use crate::peer::Home;
use crate::table::belongs;

/// How long a pass is accepted after it was made.
pub const LONGEST_AGE: Duration = Duration::from_secs(60);
/// The longest pass: a token and six short members.
const LONGEST: usize = 8192;
/// The one operation for which a pass without a token is taken: blocking the own access has to
/// work without sign-in (W-0022).
pub const WITHOUT_TOKEN: &str = "identity.BlockAccess";
/// The one operation for which a browser key alone makes a pass: a sign-in by scanned code ends
/// before there is a token (W-0022 no. 2).
const BROWSER_WITHOUT_TOKEN: &str = "identity.CompleteSignIn";
/// Keeps a signature for a pass from counting for anything else.
const DOMAIN: &[u8] = b"wallet pass 1\0";

/// Whether a session still stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    /// It stands.
    Live,
    /// It has ended.
    Ended,
    /// Nobody can tell, so the pass is refused.
    Unknown,
}

/// What the receiving part keeps itself to check passes.
pub trait Registers: Send + Sync {
    /// Whether the session stands, as `identity.WatchEnded` and `staff` tell.
    fn session(&self, id: SessionId) -> SessionState;
    /// Whether the key with this thumbprint has ended. What cannot be told counts as ended.
    fn key_ended(&self, thumbprint: &proofs::Hash) -> bool;
    /// Whether the assertion of the platform is genuine, for this session on USSD, and its
    /// request hash covers these bytes.
    fn platform_covers(&self, assertion: &str, ussd_session: &str, signed: &[u8]) -> bool;
}

/// What a part knows from its own configuration.
#[derive(Clone, Debug)]
pub struct Setup {
    /// Cell, environment and program that receive.
    pub home: Home,
    /// Identity that signs the tokens of persons.
    pub identity_issuer: String,
    /// Identity that signs the tokens of staff.
    pub staff_issuer: String,
    /// How far in the future a time may lie (`server.clockTolerance`).
    pub tolerance: Duration,
}

/// A request as it arrived.
#[derive(Clone, Copy)]
pub struct Received<'a> {
    /// The pass.
    pub pass: &'a [u8],
    /// The operation that this part is asked to carry out.
    pub operation: &'static Operation,
    /// The content as it arrived at this part.
    pub content: &'a [u8],
    /// The channel at which the edge received it; nothing in an inner part.
    pub edge: Option<Channel>,
    /// The assertion of the platform, on USSD.
    pub assertion: Option<&'a str>,
}

/// Why a pass is refused. It goes to the records of the watch and never to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassFault {
    /// Size or form.
    Form,
    /// The operation does not belong to the pass.
    Operation,
    /// Too old, or from the future.
    Time,
    /// Another content.
    Content,
    /// The session token: signature, cell, environment, audience or time.
    Token,
    /// The session has ended or cannot be read.
    Session,
    /// Another channel.
    Channel,
    /// No key, or the signature is not of this key.
    Signature,
    /// The platform does not vouch for this request on USSD.
    Assertion,
    /// The staff signatures beside the pass.
    Signatures,
}

impl From<PassFault> for GeneralError {
    /// `WLT-0003` for every fault (`ARC-064`).
    fn from(_: PassFault) -> Self {
        Self::NotAuthenticated
    }
}

/// The members of a pass.
struct Members {
    token: String,
    op: String,
    content: proofs::Hash,
    iat: proofs::Instant,
    nonce: [u8; 16],
    signature: Option<[u8; 64]>,
    /// The public key as the device shows it. No signature covers it: it counts only if its
    /// thumbprint is the one in the signed token.
    key: Option<[u8; 65]>,
    signed: Vec<u8>,
}

/// The bytes that the key of the phone or browser signs.
///
/// # Errors
/// `Form` for an empty member.
pub fn signed_bytes(
    token: &str,
    op: &str,
    content: &str,
    iat: &str,
    nonce: &str,
) -> Result<Vec<u8>, PassFault> {
    let mut object = Object::new();
    let members = [("op", op), ("bh", content), ("iat", iat), ("nonce", nonce)];
    // A member without a value is left out: a pass before sign-in has no token.
    let token = (!token.is_empty()).then_some(("token", token));
    for (name, value) in token.into_iter().chain(members) {
        let value = Value::Text(value.to_owned());
        object.put(name, value).map_err(|_| PassFault::Form)?;
    }
    Ok([DOMAIN, object.write().as_bytes()].concat())
}

fn text(object: &mut Object, name: &str) -> Result<String, PassFault> {
    match object.take(name) {
        Some(Value::Text(text)) => Ok(text),
        _ => Err(PassFault::Form),
    }
}

impl Members {
    fn read(pass: &[u8]) -> Result<Self, PassFault> {
        let form = |_: Refusal| PassFault::Form;
        let mut object = Object::read(pass, LONGEST).map_err(form)?;
        if object.write().as_bytes() != pass {
            return Err(PassFault::Form);
        }
        let token = match object.take("token") {
            None => String::new(),
            Some(Value::Text(text)) if !text.is_empty() => text,
            Some(_) => return Err(PassFault::Form),
        };
        let op = text(&mut object, "op")?;
        let content = text(&mut object, "bh")?;
        let iat = text(&mut object, "iat")?;
        let nonce = text(&mut object, "nonce")?;
        let signature = match object.take("sig") {
            None => None,
            Some(Value::Text(text)) => Some(b64::decode::<64>(&text).ok_or(PassFault::Form)?),
            Some(Value::List(_)) => return Err(PassFault::Form),
        };
        let key = match object.take("key") {
            None => None,
            Some(Value::Text(text)) => Some(b64::decode::<65>(&text).ok_or(PassFault::Form)?),
            Some(Value::List(_)) => return Err(PassFault::Form),
        };
        object.finish().map_err(form)?;
        Ok(Self {
            key,
            signed: signed_bytes(&token, &op, &content, &iat, &nonce)?,
            content: proofs::Hash::read(&content).map_err(form)?,
            iat: proofs::Instant::read(&iat).map_err(form)?,
            nonce: b64::decode(&nonce).ok_or(PassFault::Form)?,
            token,
            op,
            signature,
        })
    }
}

/// Checks passes for one part.
#[derive(Clone, Copy)]
pub struct Checker<'a> {
    /// What the part knows.
    pub setup: &'a Setup,
    /// The keys that sign session tokens.
    pub keys: &'a Keys,
    /// Ended sessions and keys, and the platform.
    pub registers: &'a dyn Registers,
}

impl Checker<'_> {
    /// Checks everything but the first use of the nonce, which [`record`](crate::record) does in
    /// the transaction that changes something. The cheap checks come first.
    ///
    /// # Errors
    /// The first check that was not passed.
    pub fn check(&self, received: &Received<'_>, now: Instant) -> Result<Passed, PassFault> {
        let members = Members::read(received.pass)?;
        let operation = received.operation;
        if !belongs(&members.op, operation, self.setup.home.part) {
            return Err(PassFault::Operation);
        }
        let made = self.in_time(members.iat, now)?;
        if members.token.is_empty() {
            return self.without_token(received, &members, made);
        }
        let own = members.op == operation.full_name;
        if own && proofs::Hash::of(received.content) != members.content {
            return Err(PassFault::Content);
        }
        let now_proofs = u64::try_from(now.unix_millis())
            .ok()
            .and_then(|millis| proofs::Instant::from_millis(millis).ok())
            .ok_or(PassFault::Time)?;
        let token = self.token(&members.token, now_proofs)?;
        let live = |id| self.registers.session(id) == SessionState::Live;
        if !token.session.is_some_and(live) {
            return Err(PassFault::Session);
        }
        if received.edge.is_some_and(|edge| edge != token.channel) {
            return Err(PassFault::Channel);
        }
        let key = self.signature(&token, &members, received.assertion)?;
        Ok(Passed::new(
            self.setup.home.cell,
            token,
            hex(key)?,
            members.op,
            members.content,
            members.nonce,
            made,
        ))
    }

    /// A pass signed by a phone or browser key alone, which names no person.
    fn without_token(
        &self,
        received: &Received<'_>,
        members: &Members,
        made: i64,
    ) -> Result<Passed, PassFault> {
        let browser = members.op == BROWSER_WITHOUT_TOKEN;
        let channel = if browser {
            Channel::Business
        } else {
            Channel::App
        };
        let elsewhere = received.edge.is_some_and(|edge| edge != channel);
        let known = browser || members.op == WITHOUT_TOKEN;
        if !known || members.op != received.operation.full_name || elsewhere {
            return Err(PassFault::Token);
        }
        if proofs::Hash::of(received.content) != members.content {
            return Err(PassFault::Content);
        }
        let shown = members.key.ok_or(PassFault::Signature)?;
        let shown = PersonKey::new(&shown).map_err(|_| PassFault::Signature)?;
        let thumbprint = self.signed_with(members, shown.thumbprint())?;
        Ok(Passed::without_token(
            self.setup.home.cell,
            hex(thumbprint)?,
            members.op.clone(),
            members.content,
            members.nonce,
            made,
            channel,
        ))
    }

    /// The signature of the key shown, which has to be the one with this thumbprint.
    fn signed_with(
        &self,
        members: &Members,
        thumbprint: proofs::Hash,
    ) -> Result<proofs::Hash, PassFault> {
        let signature = members.signature.ok_or(PassFault::Signature)?;
        let public = members.key.ok_or(PassFault::Signature)?;
        let key = PersonKey::new(&public).map_err(|_| PassFault::Signature)?;
        if key.thumbprint() != thumbprint || self.registers.key_ended(&thumbprint) {
            return Err(PassFault::Signature);
        }
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &public)
            .verify(&members.signed, &signature)
            .map_err(|_| PassFault::Signature)?;
        Ok(thumbprint)
    }

    fn in_time(&self, iat: proofs::Instant, now: Instant) -> Result<i64, PassFault> {
        let made = i64::try_from(iat.as_millis()).map_err(|_| PassFault::Time)?;
        let age = now.unix_millis().checked_sub(made).ok_or(PassFault::Time)?;
        let longest = i64::try_from(LONGEST_AGE.as_millis()).unwrap_or(0);
        let ahead = i64::try_from(self.setup.tolerance.as_millis()).unwrap_or(0);
        if age > longest || age < ahead.saturating_neg() {
            return Err(PassFault::Time);
        }
        Ok(made)
    }

    fn token(&self, text: &str, now: proofs::Instant) -> Result<Token, PassFault> {
        let audience = self.setup.home.identity(self.setup.home.part);
        let cell = proofs::CellId::read(&self.setup.home.cell.to_string())
            .map_err(|_| PassFault::Token)?;
        let millis = u64::try_from(self.setup.tolerance.as_millis()).unwrap_or(0);
        let tolerance = proofs::Tolerance::from_millis(millis).map_err(|_| PassFault::Token)?;
        let expected = |issuer| Expected {
            issuer,
            audience: &audience,
            cell: &cell,
            env: self.setup.home.env,
            now,
            tolerance,
        };
        let received = || Statement::received(text.to_owned());
        let person = expected(&self.setup.identity_issuer);
        match received().check_token::<proofs::Session>(&person, self.keys) {
            Ok(checked) => Token::person(checked.body()),
            Err(Refusal::Type) => {
                let staff = expected(&self.setup.staff_issuer);
                let checked = received()
                    .check_token::<proofs::StaffSession>(&staff, self.keys)
                    .map_err(|_| PassFault::Token)?;
                Token::staff(checked.body())
            }
            Err(_) => Err(PassFault::Token),
        }
    }

    /// The signature of the key that the token names; on USSD, which has no key, the assertion.
    fn signature(
        &self,
        token: &Token,
        members: &Members,
        assertion: Option<&str>,
    ) -> Result<proofs::Hash, PassFault> {
        let Some(thumbprint) = token.key else {
            let covered = members.signature.is_none()
                && members.key.is_none()
                && assertion.is_some_and(|assertion| {
                    let session = &token.bound_to;
                    self.registers
                        .platform_covers(assertion, session, &members.signed)
                });
            return if covered {
                Ok(proofs::Hash::of(token.bound_to.as_bytes()))
            } else {
                Err(PassFault::Assertion)
            };
        };
        self.signed_with(members, thumbprint)
    }
}
