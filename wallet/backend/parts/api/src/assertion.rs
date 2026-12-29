// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The assertion of the platform about one request (`PLT-001`, `PLT-004`). It is a hint about
//! the device and never a proof about a person.

use std::time::Duration;

use aws_lc_rs::digest::{Context, SHA256, digest};
use kit_contract::Assurance;
use kit_errors::GeneralError;
use kit_ids::Instant;
use serde_json::{Map, Value};

use crate::b64;
use crate::jose;
use crate::keyset::{KeySet, PublishedKeys};

/// The type of the platform's assertion in its header.
pub const ASSERTION_TYPE: &str = "plux-assertion+jwt";
/// The header of the request that carries it.
pub const ASSERTION_HEADER: &str = "Plux-Assertion";
/// The longest life of an assertion.
pub const ASSERTION_LIFE: Duration = Duration::from_secs(60);
/// The largest difference of the two clocks.
pub const CLOCK_DIFFERENCE: Duration = Duration::from_secs(30);
/// The longest assertion that is read.
const LONGEST: usize = 8192;
/// Every claim that the platform writes; another one refuses the assertion.
const CLAIMS: [&str; 13] = [
    "iss", "aud", "sub", "app", "env", "org", "al", "usr", "sca", "rh", "iat", "exp", "jti",
];

/// What this cell has registered with the platform.
#[derive(Clone, Debug)]
pub struct Registered {
    /// `iss`: the public address of the platform.
    pub issuer: String,
    /// `aud`: this cell.
    pub audience: String,
    /// The organisation.
    pub org: String,
    /// The app.
    pub app: String,
    /// The environment.
    pub env: String,
}

/// The request as it arrived, over which `rh` is computed.
#[derive(Clone, Copy)]
pub struct Request<'a> {
    /// The method.
    pub method: &'a str,
    /// Path and query as forwarded.
    pub path: &'a str,
    /// The body.
    pub body: &'a [u8],
}

/// What a checked assertion says.
#[derive(Clone, PartialEq, Eq)]
pub struct Assertion {
    /// The device ID, for risk and support.
    pub device: String,
    /// The level of the device.
    pub level: Assurance,
    /// Its ID, which counts once.
    pub id: String,
    /// From this instant on it is refused for its age, in milliseconds.
    pub until: i64,
}

/// Why an assertion is refused. It goes to the records and never to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssertionFault {
    /// Size, form or algorithm.
    Form,
    /// Another type.
    Type,
    /// No published key has this ID, or the set cannot be read.
    Key,
    /// The signature is not of this key.
    Signature,
    /// Another issuer.
    Issuer,
    /// Another audience.
    Audience,
    /// Not yet or no longer valid, or a longer life.
    Time,
    /// It covers another request.
    Hash,
    /// Another organisation, app or environment.
    Cell,
}

impl From<AssertionFault> for GeneralError {
    /// `WLT-0003` for every fault.
    fn from(_: AssertionFault) -> Self {
        Self::NotAuthenticated
    }
}

/// The platform's request hash: method, path with query and SHA-256 of the body, each after its
/// length in four bytes.
#[must_use]
pub fn request_hash(request: Request<'_>) -> String {
    let body = digest(&SHA256, request.body);
    let mut hash = Context::new(&SHA256);
    for field in [
        request.method.as_bytes(),
        request.path.as_bytes(),
        body.as_ref(),
    ] {
        let length = u32::try_from(field.len()).unwrap_or(u32::MAX);
        hash.update(&length.to_be_bytes());
        hash.update(field);
    }
    b64::encode(hash.finish().as_ref())
}

fn level(word: &str) -> Option<Assurance> {
    match word {
        "AL0" => Some(Assurance::Al0),
        "AL1" => Some(Assurance::Al1),
        "AL2" => Some(Assurance::Al2),
        "AL3" => Some(Assurance::Al3),
        _ => None,
    }
}

fn millis(span: Duration) -> i64 {
    i64::try_from(span.as_millis()).unwrap_or(0)
}

/// The end of the time in which it is accepted.
fn in_time(claims: &Map<String, Value>, now: i64) -> Option<i64> {
    let seconds = |name| claims.get(name).and_then(Value::as_i64);
    let made = seconds("iat")?.checked_mul(1000)?;
    let ends = seconds("exp")?.checked_mul(1000)?;
    let life = ends.checked_sub(made)?;
    let difference = millis(CLOCK_DIFFERENCE);
    let until = ends.checked_add(difference)?;
    let early = made > now.checked_add(difference)?;
    (life > 0 && life <= millis(ASSERTION_LIFE) && !early && now < until).then_some(until)
}

fn claims(
    payload: &[u8],
    registered: &Registered,
    request: Request<'_>,
    now: i64,
) -> Result<Assertion, AssertionFault> {
    use AssertionFault as Fault;
    let Ok(Value::Object(claims)) = serde_json::from_slice(payload) else {
        return Err(Fault::Form);
    };
    if claims.keys().any(|name| !CLAIMS.contains(&name.as_str())) {
        return Err(Fault::Form);
    }
    let text = |name| claims.get(name).and_then(Value::as_str);
    let same = |name, own: &str, fault| match text(name) {
        Some(found) if found == own && !own.is_empty() => Ok(()),
        _ => Err(fault),
    };
    same("iss", &registered.issuer, Fault::Issuer)?;
    same("aud", &registered.audience, Fault::Audience)?;
    let until = in_time(&claims, now).ok_or(Fault::Time)?;
    same("rh", &request_hash(request), Fault::Hash)?;
    same("org", &registered.org, Fault::Cell)?;
    same("app", &registered.app, Fault::Cell)?;
    same("env", &registered.env, Fault::Cell)?;
    let id = text("jti").filter(|id| !id.is_empty() && id.len() <= 64);
    let device = text("sub").filter(|device| !device.is_empty());
    Ok(Assertion {
        device: device.ok_or(Fault::Form)?.to_owned(),
        level: text("al").and_then(level).ok_or(Fault::Form)?,
        id: id.ok_or(Fault::Form)?.to_owned(),
        until,
    })
}

/// Checks everything but the first use of the ID.
pub(crate) async fn check<P: PublishedKeys>(
    keys: &KeySet<P>,
    registered: &Registered,
    token: &str,
    request: Request<'_>,
    now: Instant,
) -> Result<Assertion, AssertionFault> {
    let compact = jose::read(token, LONGEST).ok_or(AssertionFault::Form)?;
    if compact.typ != ASSERTION_TYPE {
        return Err(AssertionFault::Type);
    }
    let key = keys.key(&compact.kid, now).await;
    if !compact.signed_by(&key.ok_or(AssertionFault::Key)?) {
        return Err(AssertionFault::Signature);
    }
    claims(&compact.payload, registered, request, now.unix_millis())
}
