// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one place where a PIN proof is made. It takes only a stored call whose PIN was right.

use std::fmt::Write as _;

use proofs::{
    Algorithm, Common, Draft, Hash, Instant, PartyId, PinProof, PinPurpose, Text, Word as _,
};

use super::number::later;
use crate::service::PinService;
use crate::store::answer::{self, Answer, Named, Set, Slot, Step};
use crate::store::{ODD_ROW, Tx, lock_person};
use crate::{Guard, KeyService, Missing, PinError, Source};

/// Life of a PIN proof.
const LIFE: u64 = 5 * 60_000;

/// What a proof says beside the stored answer. It comes from the call, whose hash is stored.
pub(super) struct Subject<'a> {
    pub(super) party: &'a PartyId,
    pub(super) purpose: PinPurpose,
    pub(super) signed_hash: Hash,
}

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// ID and time of a new proof.
    pub(super) fn name_proof(&self, now: Instant) -> Result<Named, PinError> {
        let mut bytes = [0; 16];
        self.source.fill(&mut bytes)?;
        let [.., six, _, eight, _, _, _, _, _, _, _] = &mut bytes;
        // The two marks of a random UUID: version 4 and its variant.
        *six = (*six & 0x0f) | 0x40;
        *eight = (*eight & 0x3f) | 0x80;
        let digits = bytes.iter().fold(String::new(), |mut text, byte| {
            // Writing into a string cannot fail.
            let _ = write!(text, "{byte:02x}");
            text
        });
        let part = |from, to| digits.get(from..to).unwrap_or_default();
        let id = [
            part(0, 8),
            part(8, 12),
            part(12, 16),
            part(16, 20),
            part(20, 32),
        ]
        .join("-");
        Ok(Named {
            id: Text::read(&id).map_err(|_| ODD_ROW)?,
            at: now,
        })
    }

    /// Signs the proof of a call whose PIN was right, and stores it. Two instances that do this
    /// at the same moment both give the stored one.
    pub(super) async fn proof_of(
        &self,
        slot: Slot<'_>,
        subject: &Subject<'_>,
        now: Instant,
    ) -> Result<(Set, Option<String>), PinError> {
        let (answer, set, named) = match self.fresh_name(slot, subject.party, now).await? {
            Fresh::Done(set, proof) => return Ok((set, proof)),
            Fresh::Named(answer, set, named) => (answer, set, named),
        };
        let common = Common {
            iss: self.setup.name.clone(),
            aud: self.setup.readers.clone(),
            cell: self.setup.cell.clone(),
            env: self.setup.env,
            iat: named.at,
            exp: later(named.at, LIFE)?,
            jti: named.id.clone(),
        };
        let body = PinProof {
            subject: subject.party.clone(),
            purpose: subject.purpose,
            signed_hash: subject.signed_hash,
            channel: answer.channel,
            device: answer.device,
            set_at: set.at,
            set_by: set.way,
        };
        let key = &self.setup.proof_key;
        let draft = Draft::new(Algorithm::Es256, key, &common, &body)
            .map_err(|_| PinError::NotAvailable(Missing::Machine))?;
        let signature = self.keys.sign(key, draft.bytes()).await?;
        let signed = draft
            .sign(&signature)
            .map_err(|_| PinError::NotAvailable(Missing::KeyService))?;
        let proof = signed.as_str().to_owned();
        self.store_proof(slot, subject.party, (set, named), proof)
            .await
    }

    /// The name of the proof. One that is over is replaced: nobody has ever received it.
    async fn fresh_name(
        &self,
        slot: Slot<'_>,
        party: &PartyId,
        now: Instant,
    ) -> Result<Fresh, PinError> {
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        lock_person(&tx, party).await?;
        let answer = stored(&tx, slot).await?;
        let (set, named) = match answer.step.clone() {
            Step::Done(set, proof) => return Ok(Fresh::Done(set, proof)),
            Step::Right(set, named) => (set, named),
            _ => return Err(ODD_ROW),
        };
        if now < later(named.at, LIFE)? {
            return Ok(Fresh::Named(answer, set, named));
        }
        let named = self.name_proof(now)?;
        let step = Step::Right(set, named.clone());
        answer::go_on(&tx, slot, &step, None).await?;
        tx.commit().await?;
        Ok(Fresh::Named(answer, set, named))
    }

    async fn store_proof(
        &self,
        slot: Slot<'_>,
        party: &PartyId,
        (set, named): (Set, Named),
        proof: String,
    ) -> Result<(Set, Option<String>), PinError> {
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        lock_person(&tx, party).await?;
        match stored(&tx, slot).await?.step {
            Step::Done(set, proof) => return Ok((set, proof)),
            Step::Right(_, present) if present == named => {}
            _ => return Err(ODD_ROW),
        }
        let step = Step::Done(set, Some(proof.clone()));
        answer::go_on(&tx, slot, &step, None).await?;
        tx.commit().await?;
        Ok((set, Some(proof)))
    }
}

enum Fresh {
    Done(Set, Option<String>),
    Named(Answer, Set, Named),
}

async fn stored(tx: &Tx<'_>, slot: Slot<'_>) -> Result<Answer, PinError> {
    answer::find(tx, slot).await?.ok_or(ODD_ROW)
}
