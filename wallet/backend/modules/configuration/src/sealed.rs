// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Releases as they are stored, with their documents and signatures, read in three queries.

use std::collections::{BTreeMap, BTreeSet};

use kit_db::{Query, RowId};
use kit_ids::{Instant, StaffChangeId};

use crate::ConfigEffect;
use crate::checks::Documents;
use crate::json;
use crate::queries::{Sealed as Facts, SealedMembers, Signatures};
use crate::sign::{
    Content, Member, Signature, Trust, digest_of, effect_named, effect_of, signed, waited,
};

/// A stored release.
pub(crate) struct Release {
    pub(crate) id: RowId,
    pub(crate) number: Option<i64>,
    pub(crate) institution: String,
    pub(crate) environment: String,
    pub(crate) effect: ConfigEffect,
    pub(crate) change: Option<StaffChangeId>,
    pub(crate) not_before: Option<Instant>,
    pub(crate) effective_at: Option<Instant>,
    pub(crate) preparer: String,
    pub(crate) members: Vec<Member>,
    pub(crate) versions: Vec<(RowId, i32)>,
    pub(crate) signatures: Vec<Signature>,
}

pub(crate) type FactsRow = <Facts as Query>::Row;
pub(crate) type MemberRow = <SealedMembers as Query>::Row;
pub(crate) type SignatureRow = <Signatures as Query>::Row;

fn instant(text: Option<String>) -> Option<Instant> {
    text.and_then(|t| Instant::parse(&t).ok())
}

/// Puts the rows of the three queries together, in the order of the first.
pub(crate) fn releases(
    facts: Vec<FactsRow>,
    members: Vec<MemberRow>,
    signatures: Vec<SignatureRow>,
) -> Vec<Release> {
    let mut all: Vec<Release> = facts
        .into_iter()
        .map(
            |(id, number, institution, environment, effect, change, not_before, at, preparer)| {
                Release {
                    id,
                    number,
                    institution,
                    environment,
                    effect: effect_named(effect.as_deref()),
                    change: change.and_then(|c| StaffChangeId::from_bytes(*c.as_bytes()).ok()),
                    not_before: instant(not_before),
                    effective_at: instant(at),
                    preparer,
                    members: Vec::new(),
                    versions: Vec::new(),
                    signatures: Vec::new(),
                }
            },
        )
        .collect();
    let places: BTreeMap<RowId, usize> = all.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
    for (release, kind, name, number, content, author, version, schema) in members {
        if let Some(found) = places.get(&release).and_then(|i| all.get_mut(*i)) {
            found.versions.push((version, schema));
            found.members.push(Member {
                kind,
                name,
                number,
                content,
                author,
            });
        }
    }
    for (release, signer, key_id, bytes, at) in signatures {
        let found = places.get(&release).and_then(|i| all.get_mut(*i));
        if let (Some(found), Some(signed_at)) = (found, instant(Some(at))) {
            found.signatures.push(Signature {
                signer,
                key_id,
                bytes,
                signed_at,
            });
        }
    }
    all
}

impl Release {
    /// Its documents; nothing where one cannot be read.
    pub(crate) fn documents(&self) -> Option<Documents> {
        self.members
            .iter()
            .map(|m| Some(((m.kind.clone(), m.name.clone()), json::parse(&m.content)?)))
            .collect()
    }

    /// What its signatures must cover. Nothing where the stored effect is milder than the one
    /// that this program computes: that was never signed as it is.
    pub(crate) fn content(&self, id: &str, before: &Documents) -> Option<Content> {
        let computed = effect_of(before, &self.documents()?);
        if self.effect != ConfigEffect::Loosens && computed == ConfigEffect::Loosens {
            return None;
        }
        Some(Content {
            release: id.to_owned(),
            digest: digest_of(&self.members),
            not_before: self.not_before?,
            effect: self.effect,
        })
    }

    /// Why a part must not use this release, or its documents (CFG-047).
    pub(crate) fn accept(
        &self,
        id: &str,
        trust: &dyn Trust,
        before: &Documents,
        numbers: &BTreeMap<(String, String), i64>,
    ) -> Result<Documents, &'static str> {
        let cell = trust.cell();
        if (&self.institution, &self.environment) != (&cell.institution, &cell.environment) {
            return Err("cell");
        }
        let older = |m: &Member| {
            let held = numbers.get(&(m.kind.clone(), m.name.clone()));
            held.is_some_and(|held| m.number <= *held)
        };
        if self.members.iter().any(older) {
            return Err("old_version");
        }
        let content = self.content(id, before).ok_or("content")?;
        let mut authors: BTreeSet<&str> = self.members.iter().map(|m| m.author.as_str()).collect();
        authors.insert(&self.preparer);
        if !signed(trust, &content, &authors, &self.signatures) {
            return Err("signatures");
        }
        let at = self.effective_at.ok_or("time")?;
        let early = content.effect == ConfigEffect::Loosens
            && waited(trust, &self.signatures).is_none_or(|w| at.unix_millis() < w);
        if at.unix_millis() < content.not_before.unix_millis() || early {
            return Err("time");
        }
        self.documents().ok_or("content")
    }
}
