// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The ID token of the bank's own sign-in (`IDN-035`): compact form, one of the pinned keys
//! under its pinned algorithm, and issuer, audience, nonce and times. The algorithm that the
//! token names only has to agree; it chooses nothing, so `none` and shared secrets never hold.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, RSA_PKCS1_2048_8192_SHA256};
use aws_lc_rs::signature::{UnparsedPublicKey, VerificationAlgorithm};
use serde_json::{Map, Value};

use crate::secrets::base64;

/// How far the clock of the bank may be from the own one.
const SKEW: i64 = 60;
/// How old a token may be: it was made for a code that was just handed in.
const AGE: i64 = 600;
/// The longest token that is read.
const LONGEST: usize = 8192;

/// A pinned public key of the bank.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BankPublic {
    /// `ES256`: an uncompressed point on P-256.
    Es256(Vec<u8>),
    /// `RS256`: an RSA key of at least 2048 bits, DER.
    Rs256(Vec<u8>),
}

/// A key of the bank under its name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BankKey {
    /// `kid`.
    pub kid: String,
    /// The key and its algorithm.
    pub key: BankPublic,
}

/// `identity.external` with the pinned keys; without it `identity.mode` is `own`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Bank {
    /// The issuer of its tokens.
    pub issuer: String,
    /// The client of this institution, the only audience that is accepted.
    pub client_id: String,
    /// The scopes that are asked for.
    pub scope: String,
    /// The page where a person signs in: `https`, without a query.
    pub authorize: String,
    /// Where the bank sends the browser back to.
    pub redirect: String,
    /// The pinned keys.
    pub keys: Vec<BankKey>,
}

fn part(text: &str) -> Option<Vec<u8>> {
    let mut padded = text.replace('-', "+").replace('_', "/");
    if text.contains(['+', '/', '=']) {
        return None;
    }
    while !padded.len().is_multiple_of(4) {
        padded.push('=');
    }
    base64(&padded)
}

fn object(text: &str) -> Option<Map<String, Value>> {
    serde_json::from_slice(&part(text)?).ok()
}

impl Bank {
    /// The header names a pinned key and its algorithm, and that key has signed.
    fn signed(&self, header: &str, body: &str, signature: &str) -> Option<()> {
        let header = object(header)?;
        if header.contains_key("crit") {
            return None;
        }
        let kid = header.get("kid")?.as_str()?;
        let found = self.keys.iter().find(|key| key.kid == kid)?;
        let (name, algorithm, public): (_, &'static dyn VerificationAlgorithm, _) = match &found.key
        {
            BankPublic::Es256(public) => ("ES256", &ECDSA_P256_SHA256_FIXED, public),
            BankPublic::Rs256(public) => ("RS256", &RSA_PKCS1_2048_8192_SHA256, public),
        };
        if header.get("alg")?.as_str()? != name {
            return None;
        }
        UnparsedPublicKey::new(algorithm, public)
            .verify(body.as_bytes(), &part(signature)?)
            .ok()
    }

    /// The subject of a token that holds now, in seconds since 1970, for this client, with a
    /// nonce that `asked` accepts.
    pub(crate) fn subject(
        &self,
        token: &str,
        now: i64,
        asked: impl Fn(&str) -> bool,
    ) -> Option<String> {
        if token.len() > LONGEST {
            return None;
        }
        let (body, signature) = token.rsplit_once('.')?;
        let (header, claims) = body.split_once('.')?;
        self.signed(header, body, signature)?;
        let claims = object(claims)?;
        let text = |name: &str| claims.get(name).and_then(Value::as_str);
        let time = |name: &str| claims.get(name).and_then(Value::as_i64);
        let ours = |value: &Value| value.as_str() == Some(self.client_id.as_str());
        let audience = claims.get("aud").is_some_and(|aud| match aud {
            Value::Array(all) => all.len() == 1 && all.iter().all(ours),
            one => ours(one),
        });
        let party = claims.get("azp").is_none_or(ours);
        let issued = time("iat")?;
        let holds = text("iss") == Some(self.issuer.as_str())
            && audience
            && party
            && asked(text("nonce")?)
            && time("exp")? > now
            && issued <= now.saturating_add(SKEW)
            && issued >= now.saturating_sub(AGE)
            && claims.get("nbf").is_none_or(|from| {
                from.as_i64()
                    .is_some_and(|from| from <= now.saturating_add(SKEW))
            });
        let subject = text("sub").filter(|sub| !sub.is_empty() && sub.len() <= 255)?;
        holds.then(|| subject.to_owned())
    }
}
