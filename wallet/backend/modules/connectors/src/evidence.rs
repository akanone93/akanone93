// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What two people have signed (`CNX-104`). The module checks signatures and digest itself and
//! acts only on a registration that the signed document covers.

use std::collections::BTreeSet;

use aws_lc_rs::digest::{SHA256, digest};
use configuration::ConfigEffect;
use configuration::sign::{Content, Member, Signature, Trust, digest_of, signed};
use kit_ids::Instant;
use serde_json::Value;

use crate::ConnectorError;
use crate::module::hex;
use crate::registry::Registration;

/// A release of the configuration as its signers saw it, with their signatures.
#[derive(Debug, Clone)]
pub struct Signed {
    /// What a signature covers.
    pub content: Content,
    /// The signatures.
    pub signatures: Vec<Signature>,
    /// Every document of the release, under the digest.
    pub members: Vec<Member>,
}

impl Signed {
    /// Whether two persons, neither an author, signed exactly these documents, and the release
    /// may act by now.
    pub(crate) fn proven(&self, trust: &dyn Trust, now: Instant) -> Result<(), ConnectorError> {
        let authors: BTreeSet<&str> = self.members.iter().map(|m| m.author.as_str()).collect();
        let proven = digest_of(&self.members) == self.content.digest
            && self.content.not_before <= now
            && self.signatures.iter().all(|s| s.signed_at <= now)
            && signed(trust, &self.content, &authors, &self.signatures)
            && self.waited(trust, now);
        proven.then_some(()).ok_or(ConnectorError::SignatureMissing)
    }

    /// A release that loosens acts only after the institution's wait from the last signature.
    fn waited(&self, trust: &dyn Trust, now: Instant) -> bool {
        let wait = match self.content.effect {
            ConfigEffect::Loosens => i64::try_from(trust.loosen_wait().as_millis()).ok(),
            _ => Some(0),
        };
        let from = wait.and_then(|wait| self.signed_at().checked_add(wait));
        from.is_some_and(|from| from <= now.unix_millis())
    }

    /// The latest time at which somebody signed.
    pub(crate) fn signed_at(&self) -> i64 {
        let times = self.signatures.iter().map(|s| s.signed_at.unix_millis());
        times.max().unwrap_or(0)
    }

    /// The signed document of a connector, only if the registration carries its digest.
    pub(crate) fn document(&self, registration: &Registration) -> Result<Value, ConnectorError> {
        if registration.document_id != self.content.release {
            return Err(ConnectorError::SignatureMissing);
        }
        let member = self
            .members
            .iter()
            .find(|m| m.kind == "connectors" && m.name == registration.connector_id)
            .ok_or(ConnectorError::SignatureMissing)?;
        if digest(&SHA256, &member.content).as_ref() != registration.digest {
            return Err(ConnectorError::SignatureMissing);
        }
        configuration::json::parse(&member.content).ok_or(ConnectorError::SignatureMissing)
    }
}

/// The digest of all settings that the schema does not mark `x-environment`: what a
/// conformance report proves beside version and build.
#[must_use]
pub fn behaviour_hash(settings_schema: &Value, settings: &Value) -> String {
    let marked = |name: &str| {
        let property = settings_schema.get("properties").and_then(|p| p.get(name));
        property.and_then(|p| p.get("x-environment")) == Some(&Value::Bool(true))
    };
    let behaviour: serde_json::Map<String, Value> = settings
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(name, _)| !marked(name))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    let text = configuration::json::canonical(&Value::Object(behaviour));
    hex(digest(&SHA256, text.as_bytes()).as_ref())
}
