// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the signers of a release sign, and what a part checks before it uses one value of it
//! (CFG-040, 047, 048). The same checks run in the module and in every part.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use core::fmt::Write;
use core::future::Future;
use core::pin::Pin;
use kit_ids::{CellId, Instant, StaffChangeId};
use serde_json::Value;

use crate::ConfigEffect;
use crate::checks::Documents;
use crate::values::{Rule, Setting, rule};

/// The cell that a part serves, from its own installation.
#[derive(Clone, Debug)]
pub struct Cell {
    /// The cell.
    pub id: CellId,
    /// The institution, `ins_…`.
    pub institution: String,
    /// `test` or `live`.
    pub environment: String,
}

/// What a part trusts without asking this module.
pub trait Trust: Send + Sync {
    /// The cell of the part.
    fn cell(&self) -> &Cell;
    /// Whether this is the signature of this person's key over the message, by the part's own
    /// copy of the staff key list.
    fn verifies(&self, signer: &str, key_id: &str, message: &[u8], signature: &[u8]) -> bool;
    /// `staff.loosenWait`.
    fn loosen_wait(&self) -> Duration;
    /// Whether the release line has signed this country pack.
    fn pack_signed(&self, pack: &[u8], signature: &[u8]) -> bool;
}

/// A staff key list of Ed25519 keys and the key of the release line.
pub struct KeyList {
    /// The cell.
    pub cell: Cell,
    /// Public keys by signer and key ID.
    pub keys: BTreeMap<(String, String), Vec<u8>>,
    /// The public key of the release line.
    pub release_line: Vec<u8>,
    /// `staff.loosenWait`.
    pub loosen_wait: Duration,
}

impl Trust for KeyList {
    fn cell(&self) -> &Cell {
        &self.cell
    }

    fn verifies(&self, signer: &str, key_id: &str, message: &[u8], signature: &[u8]) -> bool {
        let key = self.keys.get(&(signer.to_owned(), key_id.to_owned()));
        key.is_some_and(|key| {
            let key = UnparsedPublicKey::new(&ED25519, key);
            key.verify(message, signature).is_ok()
        })
    }

    fn loosen_wait(&self) -> Duration {
        self.loosen_wait
    }

    fn pack_signed(&self, pack: &[u8], signature: &[u8]) -> bool {
        let key = UnparsedPublicKey::new(&ED25519, &self.release_line);
        key.verify(pack, signature).is_ok()
    }
}

/// One signature of a person.
#[derive(Clone, Debug)]
pub struct Signature {
    /// The person.
    pub signer: String,
    /// The key.
    pub key_id: String,
    /// The signature.
    pub bytes: Vec<u8>,
    /// When it was given; signed with the content.
    pub signed_at: Instant,
}

/// What a signature covers besides the cell, the signer and the time.
#[derive(Clone, Debug)]
pub struct Content {
    /// The release, `cfg_…`.
    pub release: String,
    /// The digest over all its documents, as hex.
    pub digest: String,
    /// The earliest time at which it may act.
    pub not_before: Instant,
    /// Whether it tightens, keeps or loosens.
    pub effect: ConfigEffect,
}

impl Content {
    /// The bytes that a person signs. Each part has its length in front.
    #[must_use]
    pub fn message(&self, cell: &Cell, signer: &str, signed_at: Instant) -> Vec<u8> {
        let (not_before, signed_at) = (self.not_before.to_string(), signed_at.to_string());
        framed(&[
            "config-release-v1",
            &cell.institution,
            &cell.environment,
            &self.release,
            &self.digest,
            &not_before,
            word(self.effect),
            signer,
            &signed_at,
        ])
    }
}

fn framed(parts: &[&str]) -> Vec<u8> {
    let mut message = Vec::new();
    for part in parts {
        message.extend(u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
        message.extend(part.as_bytes());
    }
    message
}

/// The content of the clearing of one stop of one feature (CFG-044). The scope is the whole
/// cell: a switch has no narrower one.
#[derive(Clone, Debug)]
pub struct Clearing {
    /// The feature.
    pub feature: String,
    /// The number of the stop that is cleared.
    pub number: i64,
    /// When the clearing was asked for.
    pub asked_at: Instant,
}

/// The statement that a release is active, which only a cell named `test` makes (CFG-051).
#[derive(Clone, Debug)]
pub struct Activation {
    /// The release, `cfg_…`.
    pub release: String,
    /// The digest over all its documents, as hex.
    pub digest: String,
    /// The number of its snapshot.
    pub snapshot: i64,
    /// Since when it acts.
    pub active_at: Instant,
}

/// What the signers of a change of `staff` sign.
#[derive(Clone, Debug)]
pub enum Subject {
    /// A release.
    Release(Content),
    /// The clearing of an emergency switch.
    Clearing(Clearing),
    /// The statement that a release is active in `test`.
    Activation(Activation),
}

impl Subject {
    /// The bytes that a person signs. The three kinds never give the same bytes.
    #[must_use]
    pub fn message(&self, cell: &Cell, signer: &str, signed_at: Instant) -> Vec<u8> {
        let at = signed_at.to_string();
        match self {
            Self::Release(content) => content.message(cell, signer, signed_at),
            Self::Clearing(c) => framed(&[
                "config-switch-clear-v1",
                &cell.id.to_string(),
                &cell.institution,
                &cell.environment,
                &c.feature,
                "cell",
                &c.number.to_string(),
                &c.asked_at.to_string(),
                signer,
                &at,
            ]),
            // No ID of the cell: the statement is read in the `live` cell of the institution.
            Self::Activation(a) => framed(&[
                "config-release-active-v1",
                &cell.institution,
                &cell.environment,
                &a.release,
                &a.digest,
                &a.snapshot.to_string(),
                &a.active_at.to_string(),
                signer,
                &at,
            ]),
        }
    }
}

pub(crate) const fn word(effect: ConfigEffect) -> &'static str {
    match effect {
        ConfigEffect::Tightens => "tightens",
        ConfigEffect::Neutral => "neutral",
        ConfigEffect::Loosens => "loosens",
    }
}

/// What nothing can read is taken as loosening.
pub(crate) fn effect_named(word: Option<&str>) -> ConfigEffect {
    match word {
        Some("tightens") => ConfigEffect::Tightens,
        Some("neutral") => ConfigEffect::Neutral,
        _ => ConfigEffect::Loosens,
    }
}

/// One document of a release with what the digest covers.
#[derive(Clone, Debug)]
pub struct Member {
    /// The kind.
    pub kind: String,
    /// The name.
    pub name: String,
    /// The number of the version.
    pub number: i64,
    /// Its canonical bytes.
    pub content: Vec<u8>,
    /// Who wrote it.
    pub author: String,
}

/// The SHA-256 of bytes, as hex.
pub(crate) fn hash_hex(bytes: &[u8]) -> String {
    let hash = digest(&SHA256, bytes);
    let mut text = String::new();
    for byte in hash.as_ref() {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// The digest of the documents of a release, computed from their bytes. It is the same as
/// `config.digest` of the database.
#[must_use]
pub fn digest_of(members: &[Member]) -> String {
    let mut lines: Vec<_> = members
        .iter()
        .map(|m| {
            let hash = hash_hex(&m.content);
            (
                &m.kind,
                &m.name,
                format!("{} {} {} {hash}", m.kind, m.name, m.number),
            )
        })
        .collect();
    lines.sort();
    let text: Vec<_> = lines.into_iter().map(|(_, _, line)| line).collect();
    hash_hex(text.join("\n").as_bytes())
}

/// Whether two signatures of two persons hold over this content; neither of them wrote a part
/// of it.
#[must_use]
pub fn signed(
    trust: &dyn Trust,
    content: &Content,
    authors: &BTreeSet<&str>,
    signatures: &[Signature],
) -> bool {
    signed_in(trust, trust.cell(), content, authors, signatures)
}

/// [`signed`] for the signatures of another cell of the same institution.
pub(crate) fn signed_in(
    trust: &dyn Trust,
    cell: &Cell,
    content: &Content,
    authors: &BTreeSet<&str>,
    signatures: &[Signature],
) -> bool {
    two(trust, authors, signatures, |s| {
        content.message(cell, &s.signer, s.signed_at)
    })
}

/// [`signed`] for any subject, in the cell that signed it.
#[must_use]
pub(crate) fn signed_for(
    trust: &dyn Trust,
    cell: &Cell,
    subject: &Subject,
    excluded: &BTreeSet<&str>,
    signatures: &[Signature],
) -> bool {
    two(trust, excluded, signatures, |s| {
        subject.message(cell, &s.signer, s.signed_at)
    })
}

fn two(
    trust: &dyn Trust,
    excluded: &BTreeSet<&str>,
    signatures: &[Signature],
    message: impl Fn(&Signature) -> Vec<u8>,
) -> bool {
    let good: BTreeSet<&str> = signatures
        .iter()
        .filter(|s| !excluded.contains(s.signer.as_str()))
        .filter(|s| trust.verifies(&s.signer, &s.key_id, &message(s), &s.bytes))
        .map(|s| s.signer.as_str())
        .collect();
    good.len() >= 2
}

/// The earliest time at which a loosening with these signatures may act.
pub(crate) fn waited(trust: &dyn Trust, signatures: &[Signature]) -> Option<i64> {
    let wait = i64::try_from(trust.loosen_wait().as_millis()).ok()?;
    let last = signatures.iter().map(|s| s.signed_at.unix_millis()).max()?;
    last.checked_add(wait)
}

fn worst(a: ConfigEffect, b: ConfigEffect) -> ConfigEffect {
    use ConfigEffect::{Loosens, Neutral, Tightens};
    match (a, b) {
        (Loosens, _) | (_, Loosens) => Loosens,
        (Tightens, _) | (_, Tightens) => Tightens,
        _ => Neutral,
    }
}

/// What a change of one setting does (CFG-048).
fn of_setting(key: &str, old: Option<&Value>, new: Option<&Value>) -> ConfigEffect {
    use ConfigEffect::{Loosens, Neutral, Tightens};
    if old == new {
        return Neutral;
    }
    let Some((rule, _)) = rule(key) else {
        return Loosens;
    };
    match (old, new) {
        // A bound that is added is stricter; a choice that is added is not.
        (None, Some(_)) if matches!(rule, Rule::Max | Rule::Min | Rule::MayAdd) => Tightens,
        (Some(old), Some(new)) if rule != Rule::Free => {
            match (Setting::read(rule, old), Setting::read(rule, new)) {
                (Some(old), Some(new)) if old == new => Neutral,
                (Some(old), Some(new)) if new.keeps(rule, &old) => Tightens,
                _ => Loosens,
            }
        }
        _ => Loosens,
    }
}

/// Whether the documents of a release loosen, against those in force before it. A new
/// document and a change of anything without a direction loosen.
#[must_use]
pub fn effect_of(before: &Documents, changed: &Documents) -> ConfigEffect {
    let mut found = ConfigEffect::Neutral;
    for (key, new) in changed {
        let both = before
            .get(key)
            .and_then(Value::as_object)
            .zip(new.as_object());
        let Some((old, new)) = both else {
            return ConfigEffect::Loosens;
        };
        let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
        for name in names.iter().filter(|n| n.as_str() != "values") {
            if old.get(name.as_str()) != new.get(name.as_str()) {
                return ConfigEffect::Loosens;
            }
        }
        let values = |d: &serde_json::Map<String, Value>| {
            d.get("values")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default()
        };
        let (old, new) = (values(old), values(new));
        let keys: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
        for key in keys {
            found = worst(found, of_setting(key, old.get(key), new.get(key)));
        }
    }
    found
}

/// A change that the module asks `staff` to open.
#[derive(Clone, Debug)]
pub struct Proposal {
    /// What the signers sign.
    pub content: Subject,
    /// Who prepares it; this person cannot sign (STF-031).
    pub preparer: String,
}

/// Where a change of `staff` stands.
#[derive(Clone, Debug)]
pub enum Outcome {
    /// Not all signatures are there.
    Open,
    /// The signatures of its class are there.
    Signed(Vec<Signature>),
    /// It expired, was withdrawn or somebody objected.
    Ended,
}

/// `staff` did not answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreachable;

/// An answer of `staff`.
pub type Pending<'a, T> = Pin<Box<dyn Future<Output = Result<T, Unreachable>> + Send + 'a>>;

/// The changes of `staff`, as far as this module needs them.
pub trait Changes: Send + Sync {
    /// Opens a change.
    fn prepare(&self, proposal: Proposal) -> Pending<'_, StaffChangeId>;
    /// Where it stands.
    fn outcome(&self, change: StaffChangeId) -> Pending<'_, Outcome>;
}
