// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Snapshots with the evidence of their signatures, for the parts and the watch (CFG-047, 049).

use std::collections::BTreeMap;

use kit_db::{Context, DbError, Query, RowId};
use kit_errors::GeneralError;

use crate::module::{Configuration, Stop, code, damaged, database, id};
use crate::queries::{
    ChainIds, Newest, Sealed, SealedMembers, Signatures, SwitchSignatures, SwitchStates,
};
use crate::sealed::{Release, SignatureRow, releases};
use crate::sign::hash_hex;
use crate::{
    ConfigDocument, ConfigReleaseEvidence, ConfigReleaseMember, ConfigSignature, ConfigSnapshot,
    ConfigSwitchState, base64,
};

/// Snapshots in one answer of a watcher.
const WATCHED: i64 = 20;

fn staff(text: &str) -> Result<kit_ids::StaffId, Stop> {
    kit_ids::StaffId::parse(text).map_err(damaged)
}

pub(crate) fn signature(row: SignatureRow) -> Result<(RowId, ConfigSignature), Stop> {
    let (release, signer, key_id, bytes, at) = row;
    let signature = ConfigSignature {
        signer_id: kit_ids::StaffId::parse(&signer).map_err(damaged)?,
        key_id: code(&key_id)?,
        signature: base64::encode(&bytes)?,
        signed_at: kit_ids::Instant::parse(&at).map_err(damaged)?,
    };
    Ok((release, signature))
}

async fn switches(ctx: &mut Context) -> Result<Vec<ConfigSwitchState>, Stop> {
    let (states, signatures) = ctx
        .read(async |rx| {
            let states = rx.all::<SwitchStates>(()).await?;
            Ok::<_, DbError>((states, rx.all::<SwitchSignatures>(()).await?))
        })
        .await
        .map_err(database)?;
    let instant = |text: String| kit_ids::Instant::parse(&text).map_err(damaged);
    let of_one = |(name, stopped, number, asked_at, asker): <SwitchStates as Query>::Row| {
        let signed = signatures.iter().filter(|s| s.0 == name);
        let signed = signed.map(|(_, signer, key_id, bytes, at)| {
            Ok(ConfigSignature {
                signer_id: staff(signer)?,
                key_id: code(key_id)?,
                signature: base64::encode(bytes)?,
                signed_at: instant(at.clone())?,
            })
        });
        Ok(ConfigSwitchState {
            feature: code(&name)?,
            stopped,
            number: u64::try_from(number).map_err(damaged)?,
            asked_at: asked_at.map(instant).transpose()?,
            asker_id: asker.map(|a| staff(&a)).transpose()?,
            signatures: signed.collect::<Result<_, Stop>>()?,
        })
    };
    states.into_iter().map(of_one).collect()
}

impl Configuration {
    /// Every release up to the newest, in the order of its number.
    async fn history(&self, ctx: &mut Context) -> Result<Vec<Release>, Stop> {
        ctx.read_boxed(|rx| {
            Box::pin(async move {
                let newest = rx.optional::<Newest>(()).await?.map_or(0, |(n,)| n);
                let ids = rx.all::<ChainIds>((0, newest)).await?;
                let ids: Vec<RowId> = ids.into_iter().map(|r| r.0).collect();
                let facts = rx.all::<Sealed>((&ids,)).await?;
                let members = rx.all::<SealedMembers>((&ids,)).await?;
                let signatures = rx.all::<Signatures>((&ids,)).await?;
                Ok::<_, DbError>(releases(facts, members, signatures))
            })
        })
        .await
        .map_err(database)
    }

    fn evidence(&self, release: &Release) -> Result<ConfigReleaseEvidence, Stop> {
        let rows = release.signatures.iter().map(|s| {
            let at = s.signed_at.to_string();
            signature((
                release.id,
                s.signer.clone(),
                s.key_id.clone(),
                s.bytes.clone(),
                at,
            ))
            .map(|(_, s)| s)
        });
        let hashes = release
            .members
            .iter()
            .map(|m| kit_contract::Hash::parse(&hash_hex(&m.content)).map_err(damaged));
        Ok(ConfigReleaseEvidence {
            release_id: id(release.id)?,
            cell_id: self.reader.trust().cell().id,
            change_id: release.change.ok_or_else(|| damaged(()))?,
            signatures: rows.collect::<Result<_, _>>()?,
            content_hashes: hashes.collect::<Result<_, _>>()?,
            effective_at: release.effective_at.ok_or_else(|| damaged(()))?,
            effect: release.effect,
            not_before: release.not_before.ok_or_else(|| damaged(()))?,
            preparer_id: staff(&release.preparer)?,
            members: release
                .members
                .iter()
                .map(|m| {
                    Ok(ConfigReleaseMember {
                        kind: code(&m.kind)?,
                        name: code(&m.name)?,
                        number: u64::try_from(m.number).map_err(damaged)?,
                        author_id: staff(&m.author)?,
                    })
                })
                .collect::<Result<_, Stop>>()?,
        })
    }

    /// The snapshots of the numbers that are asked for, with all evidence up to each.
    fn snapshots(
        &self,
        all: &[Release],
        wanted: impl Fn(i64) -> bool,
    ) -> Result<Vec<ConfigSnapshot>, Stop> {
        let mut documents: BTreeMap<(String, String), ConfigDocument> = BTreeMap::new();
        let mut evidence = Vec::new();
        let mut found = Vec::new();
        for release in all {
            for (member, (version, schema)) in release.members.iter().zip(&release.versions) {
                let document = ConfigDocument {
                    version_id: id(*version)?,
                    kind: code(&member.kind)?,
                    name: code(&member.name)?,
                    number: u64::try_from(member.number).map_err(damaged)?,
                    schema_version: u32::try_from(*schema).map_err(damaged)?,
                    content: base64::encode(&member.content)?,
                    content_hash: kit_contract::Hash::parse(&hash_hex(&member.content))
                        .map_err(damaged)?,
                };
                documents.insert((member.kind.clone(), member.name.clone()), document);
            }
            evidence.push(self.evidence(release)?);
            let number = release.number.ok_or_else(|| damaged(()))?;
            if wanted(number) {
                found.push(ConfigSnapshot {
                    number: u64::try_from(number).map_err(damaged)?,
                    created_at: release.effective_at.ok_or_else(|| damaged(()))?,
                    documents: documents.values().cloned().collect(),
                    evidence: evidence.clone(),
                });
            }
        }
        Ok(found)
    }

    pub(crate) async fn snapshot(
        &self,
        ctx: &mut Context,
        request: crate::GetSnapshotRequest,
    ) -> Result<crate::GetSnapshotResponse, Stop> {
        let all = self.history(ctx).await?;
        let newest = all.last().and_then(|r| r.number);
        let number = match request.number {
            Some(number) => i64::try_from(number).ok(),
            None => newest,
        };
        let found = self.snapshots(&all, |n| Some(n) == number)?;
        let snapshot = found.into_iter().next().ok_or(GeneralError::NotFound)?;
        Ok(crate::GetSnapshotResponse { snapshot })
    }

    pub(crate) async fn watched(
        &self,
        ctx: &mut Context,
        request: crate::WatchSnapshotsRequest,
    ) -> Result<crate::WatchSnapshotsResponse, Stop> {
        let all = self.history(ctx).await?;
        let after = i64::try_from(request.after_number).unwrap_or(i64::MAX);
        let last = after.saturating_add(WATCHED);
        let snapshots = self.snapshots(&all, |n| n > after && n <= last)?;
        let switches = switches(ctx).await?;
        Ok(crate::WatchSnapshotsResponse {
            snapshots,
            switches,
        })
    }
}
