// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The platform: its assertion key, its published set and the assertions of its gateway.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use api::{ASSERTION_TYPE, PublishedKeys, Registered, Request, base64url as b64, request_hash};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use kit_ids::Instant;
use serde_json::{Value, json};

use crate::sure::{Sure as _, system};

/// What the contract suite asks of a platform; a real one answers it too.
pub trait Gateway: PublishedKeys {
    /// What the cell has registered.
    fn registered(&self) -> Registered;
    /// An assertion about this request, for a device of this level (`AL0` to `AL3`).
    fn assertion(&self, level: &str, request: Request<'_>, now: Instant) -> Option<String>;
}

/// Everything of an assertion, so that a test can change one thing.
#[derive(Clone)]
pub struct Claims {
    /// The header.
    pub header: Value,
    /// The payload.
    pub payload: Value,
}

/// The simulator. A clone shares the keys and the count of reads.
#[derive(Clone)]
pub struct SimulatedPlatform {
    key: Arc<EcdsaKeyPair>,
    /// The ID under which the key is published.
    pub kid: String,
    /// How often the published set was read.
    pub reads: Arc<AtomicU64>,
    /// Makes the address unreachable.
    pub down: Arc<AtomicBool>,
    next: Arc<AtomicU64>,
}

impl Default for SimulatedPlatform {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulatedPlatform {
    /// A platform with a fresh key.
    #[must_use]
    pub fn new() -> Self {
        let key = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).sure();
        Self {
            key: Arc::new(key),
            kid: "assertion-1".to_owned(),
            reads: Arc::default(),
            down: Arc::default(),
            next: Arc::default(),
        }
    }

    /// The published set, in the form of the platform.
    #[must_use]
    pub fn key_set(&self) -> Vec<u8> {
        let public = self.key.public_key().as_ref();
        let (x, y) = public.get(1..).and_then(|p| p.split_at_checked(32)).sure();
        json!({"keys": [{"kty": "EC", "crv": "P-256", "alg": "ES256", "use": "sig",
            "kid": self.kid, "x": b64(x), "y": b64(y)}]})
        .to_string()
        .into_bytes()
    }

    /// The claims of a genuine assertion.
    #[must_use]
    pub fn claims(&self, level: &str, request: Request<'_>, now: Instant) -> Claims {
        let seconds = now.unix_millis().div_euclid(1000);
        let jti = self.next.fetch_add(1, Ordering::Relaxed);
        let own = self.registered();
        Claims {
            header: json!({"alg": "ES256", "typ": ASSERTION_TYPE, "kid": self.kid}),
            payload: json!({"iss": own.issuer, "aud": own.audience, "org": own.org,
                "app": own.app, "env": own.env, "sub": "device-1", "al": level,
                "rh": request_hash(request), "iat": seconds, "exp": seconds.saturating_add(60),
                "jti": format!("jti-{jti}")}),
        }
    }

    /// The statement over these claims with the key of the platform. An `alg` of `none` gets
    /// an empty signature.
    #[must_use]
    pub fn sign(&self, claims: &Claims) -> String {
        let header = b64(claims.header.to_string().as_bytes());
        let signed = format!("{header}.{}", b64(claims.payload.to_string().as_bytes()));
        if claims.header.get("alg").is_some_and(|alg| alg == "none") {
            return format!("{signed}.");
        }
        let signature = self.key.sign(&system(), signed.as_bytes()).sure();
        format!("{signed}.{}", b64(signature.as_ref()))
    }
}

impl PublishedKeys for SimulatedPlatform {
    fn fetch(&self) -> impl Future<Output = Option<Vec<u8>>> + Send {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let set = (!self.down.load(Ordering::SeqCst)).then(|| self.key_set());
        core::future::ready(set)
    }
}

impl Gateway for SimulatedPlatform {
    fn registered(&self) -> Registered {
        Registered {
            issuer: "https://platform.test".to_owned(),
            audience: "cell-audience".to_owned(),
            org: "org-1".to_owned(),
            app: "app-1".to_owned(),
            env: "env-1".to_owned(),
        }
    }

    fn assertion(&self, level: &str, request: Request<'_>, now: Instant) -> Option<String> {
        Some(self.sign(&self.claims(level, request, now)))
    }
}
