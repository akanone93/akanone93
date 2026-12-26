// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The second source of the snapshot: the answers of `config.WatchSnapshots` (CFG-047, 111).
//! Nothing in an answer is believed: every release is checked as one from the database is, and
//! only the content that its signatures cover becomes a document.

use kit_db::RowId;

use crate::reader::{LoadError, Reader, Snapshot, apply, finish};
use crate::sealed::Release;
use crate::sign::{Member, Signature, Trust};
use crate::{ConfigReleaseEvidence, ConfigSnapshot, base64};

fn row(bytes: [u8; 16]) -> RowId {
    RowId::new(bytes)
}

/// The release that made this snapshot, as far as the answer can tell it.
fn release(snapshot: &ConfigSnapshot, trust: &dyn Trust) -> Result<Release, LoadError> {
    let number = i64::try_from(snapshot.number).ok();
    let evidence: Option<&ConfigReleaseEvidence> = snapshot.evidence.last();
    let refused = |why| LoadError::Unsigned {
        release: evidence.map_or_else(String::new, |e| e.release_id.to_string()),
        why,
    };
    let evidence = evidence.ok_or_else(|| refused("evidence"))?;
    let cell = trust.cell();
    if evidence.cell_id != cell.id {
        return Err(refused("cell"));
    }
    let (mut members, mut versions) = (Vec::new(), Vec::new());
    for member in &evidence.members {
        let found = snapshot
            .documents
            .iter()
            .find(|d| (&d.kind, &d.name, d.number) == (&member.kind, &member.name, member.number));
        let document = found.ok_or_else(|| refused("content"))?;
        let schema = i32::try_from(document.schema_version).map_err(|_| refused("content"))?;
        versions.push((row(document.version_id.to_bytes()), schema));
        members.push(Member {
            kind: member.kind.as_str().to_owned(),
            name: member.name.as_str().to_owned(),
            number: i64::try_from(member.number).map_err(|_| refused("old_version"))?,
            content: base64::decode(document.content.as_str()).ok_or_else(|| refused("content"))?,
            author: member.author_id.to_string(),
        });
    }
    let signatures = evidence.signatures.iter().map(|s| {
        Ok(Signature {
            signer: s.signer_id.to_string(),
            key_id: s.key_id.as_str().to_owned(),
            bytes: base64::decode(s.signature.as_str()).ok_or_else(|| refused("signatures"))?,
            signed_at: s.signed_at,
        })
    });
    Ok(Release {
        id: row(evidence.release_id.to_bytes()),
        number,
        institution: cell.institution.clone(),
        environment: cell.environment.clone(),
        effect: evidence.effect,
        change: Some(evidence.change_id),
        not_before: Some(evidence.not_before),
        effective_at: Some(evidence.effective_at),
        preparer: evidence.preparer_id.to_string(),
        members,
        versions,
        signatures: signatures.collect::<Result<_, LoadError>>()?,
    })
}

impl Reader {
    /// Takes the answer to "which snapshots follow number `after`", where `after` is the
    /// number that was held when the question was asked. An empty answer says that nothing is
    /// newer. Says whether a newer snapshot is in force now.
    ///
    /// # Errors
    /// The check that fails; the snapshot in memory stays. `Missing` if there is none at all.
    pub fn follow(&self, answer: &[ConfigSnapshot]) -> Result<bool, LoadError> {
        let held = self.snapshot();
        if answer.is_empty() {
            if held.number == 0 {
                return Err(LoadError::Missing);
            }
            self.fresh();
            return Ok(false);
        }
        let next = self.checked(&held, answer);
        self.adopt(&held, next)
    }

    fn checked(&self, held: &Snapshot, answer: &[ConfigSnapshot]) -> Result<Snapshot, LoadError> {
        let mut next: Option<Snapshot> = None;
        for snapshot in answer {
            let found = release(snapshot, self.trust())?;
            // `apply` refuses every number but the next one, so no older one comes back.
            let base = next.as_ref().unwrap_or(held);
            next = Some(apply(base, std::slice::from_ref(&found), self.trust())?);
        }
        finish(next.ok_or(LoadError::Missing)?, self.compiler())
    }
}
