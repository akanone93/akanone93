// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Security keys (STF-010, STF-011).

use kit_contract::Admitted;
use kit_db::{RowId, Tx};
use kit_ids::{CredentialId, StaffId};
use proofs::{Effect, Hash, Object, StaffContent, StaffKind, Value, Word};

use crate::changes::{code, key_changed, session_ended};
use crate::fault::Fault;
use crate::module::{Core, asking, id, staff_row, standing, two};
use crate::persons::version;
use crate::queries::{
    AddFurtherKey, EndOneKey, EndSessions, Enrol, KeyById, KeyRow, KeysOfPerson, SessionsOfKey,
};
use crate::settings::Rules;
use crate::signin::counted;
use crate::webauthn::{Registered, decode, encode, registered, signed, url};
use crate::{
    AddKeyRequest, AddKeyResponse, EndKeyRequest, EndKeyResponse, Outside, StaffError, StaffKey,
    StaffKeyKind, StaffKeyRegistration, StaffKeyState, StaffPersonState, op,
};

const DAY: u64 = 24 * 60 * 60 * 1000;

pub(crate) fn key_view(person: StaffId, row: &KeyRow) -> Result<StaffKey, Fault> {
    let (key, credential, _, model, kind, state, used, _) = row;
    Ok(StaffKey {
        id: id(*key, CredentialId::from_bytes)?,
        person_id: person,
        credential_id: encode(credential).ok_or(Fault::Damaged)?,
        model: code(model)?,
        kind: StaffKeyKind::of(kind).ok_or(Fault::Damaged)?,
        state: StaffKeyState::of(state).ok_or(Fault::Damaged)?,
        last_used_at: used.map(|at| at.0),
    })
}

/// The challenge that a browser signs while it makes a key: it holds for one person in one
/// version, so that no registration serves twice.
fn registration_challenge(person: StaffId, etag: i64) -> String {
    let text = format!("wallet staff key 1\0{person}\0{etag}");
    url(Hash::of(text.as_bytes()).as_bytes())
}

/// The content of the kind `access` that the person signs for a further key, good for the
/// business of one day.
fn further_key(person: StaffId, etag: i64, key: &Registered, now: u64) -> Option<StaffContent> {
    let mut entry = Object::new();
    let credential = encode(&key.credential)?;
    let public = encode(&key.public)?;
    let words = [
        ("credential", credential.as_str().to_owned()),
        ("key", public.as_str().to_owned()),
        ("person", person.to_string()),
    ];
    for (name, value) in words {
        entry.put(name, Value::Text(value)).ok()?;
    }
    let day = now.checked_sub(now.checked_rem(DAY)?)?;
    let at = |millis| proofs::Instant::from_millis(millis).ok();
    Some(StaffContent {
        kind: StaffKind::Access,
        op: Word::read("staff.AddKey").ok()?,
        reference: Word::read(&format!("{person}:{etag}")).ok()?,
        digest: Hash::of(entry.write().as_bytes()),
        effect: Effect::Neutral,
        amount: None,
        currency: None,
        to: None,
        not_before: at(day)?,
        expires: at(day.checked_add(DAY)?)?,
    })
}

impl<O: Outside + 'static> Core<O> {
    /// The registration that the maker's certificate, the browser and the settings accept.
    fn accepted_key(
        &self,
        rules: &Rules,
        registration: &StaffKeyRegistration,
        challenge: &str,
    ) -> Result<Registered, Fault> {
        let attested = |statement: &[u8], hash: &[u8; 32]| self.outside.attested(statement, hash);
        let key = registered(registration, challenge, attested, &self.trust);
        let key = key.filter(|key| rules.set.models.contains(&key.model));
        key.ok_or_else(|| StaffError::KeyNotAccepted.into())
    }

    /// One of the first two keys of an invited person.
    pub(crate) async fn enrol(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        (person, by, with): (StaffId, StaffId, StaffId),
        (etag, registration): (&kit_contract::Token, &StaffKeyRegistration),
    ) -> Result<StaffKey, Fault> {
        let challenge = registration_challenge(person, version(etag)?);
        let key = self.accepted_key(rules, registration, &challenge)?;
        let entry = CredentialId::new(&*self.clock, &*self.random);
        let params = (
            staff_row(person),
            staff_row(by),
            staff_row(with),
            RowId::new(entry.to_bytes()),
            key.credential.as_slice(),
            key.public.as_slice(),
            key.thumbprint.as_slice(),
            key.model.as_str(),
            registration.kind.code(),
        );
        let word = tx.optional::<Enrol>(params).await?;
        self.entered(tx, (person, entry), word).await
    }

    /// What the database has said about a new key.
    async fn entered(
        &self,
        tx: &mut Tx<'_>,
        (person, entry): (StaffId, CredentialId),
        word: Option<(String,)>,
    ) -> Result<StaffKey, Fault> {
        match word.ok_or(Fault::Damaged)?.0.as_str() {
            "ok" => {}
            "taken" => return Err(StaffError::KeyNotAccepted.into()),
            "signers" => return Err(StaffError::SamePerson.into()),
            "state" => return Err(StaffError::PersonNotActive.into()),
            _ => return Err(Fault::Damaged),
        }
        let keys = tx.all::<KeysOfPerson>((staff_row(person),)).await?;
        let row = RowId::new(entry.to_bytes());
        let added = keys.iter().find(|key| key.0 == row);
        key_view(person, added.ok_or(Fault::Damaged)?)
    }

    pub(crate) async fn add_key(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AddKey>,
        request: &AddKeyRequest,
    ) -> Result<AddKeyResponse, Fault> {
        let (first, second) = two(admitted)?;
        let rules = self.rules(tx).await?;
        rules.fresh()?;
        let person = request.person_id;
        let admin = if first == person { second } else { first };
        standing(tx, &[first, second], Some(person)).await?;
        let found = self.person(tx, person).await?;
        if found.state != StaffPersonState::Active {
            return Err(StaffError::PersonNotActive.into());
        }
        let etag = version(&found.etag)?;
        let challenge = registration_challenge(person, etag);
        let key = self.accepted_key(&rules, &request.key, &challenge)?;
        self.signed_by_own_key(tx, &rules, (person, etag, &key), request)
            .await?;
        let entry = CredentialId::new(&*self.clock, &*self.random);
        let params = (
            staff_row(person),
            staff_row(admin),
            RowId::new(entry.to_bytes()),
            key.credential.as_slice(),
            key.public.as_slice(),
            key.thumbprint.as_slice(),
            key.model.as_str(),
            request.key.kind.code(),
        );
        let word = tx.optional::<AddFurtherKey>(params).await?;
        let added = self.entered(tx, (person, entry), word).await?;
        key_changed(tx, (person, added.id), "added").await?;
        Ok(AddKeyResponse { key: added })
    }

    /// An active key of the person has signed exactly this new key (STF-011).
    async fn signed_by_own_key(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        (person, etag, key): (StaffId, i64, &Registered),
        request: &AddKeyRequest,
    ) -> Result<(), Fault> {
        let signature = &request.person_signature;
        let now = u64::try_from(self.clock.now().unix_millis()).map_err(|_| Fault::Damaged)?;
        let content = further_key(person, etag, key, now).ok_or(Fault::Damaged)?;
        let nonce = decode(&signature.nonce).and_then(|n| <[u8; 32]>::try_from(n).ok());
        let challenge = nonce.and_then(|nonce| content.challenge(&nonce).ok());
        let credential = decode(&signature.credential_id);
        let keys = tx.all::<KeysOfPerson>((staff_row(person),)).await?;
        let own = keys.iter().find(|own| {
            Some(&own.1) == credential.as_ref()
                && own.5 == "active"
                && rules.set.models.contains(&own.3)
        });
        let proven = own.zip(challenge).is_some_and(|(own, challenge)| {
            signed(signature, &challenge.write(), &own.2, &self.trust)
        });
        // A counter that does not rise tells of a copy of the key or of a repeat.
        let Some(own) = own.filter(|_| proven) else {
            return Err(StaffError::KeyNotAccepted.into());
        };
        if !counted(tx, own.0, signature).await? {
            return Err(StaffError::KeyNotAccepted.into());
        }
        Ok(())
    }

    pub(crate) async fn end_key(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndKey>,
        request: &EndKeyRequest,
    ) -> Result<EndKeyResponse, Fault> {
        let (by, _) = asking(admitted)?;
        let row = RowId::new(request.key_id.to_bytes());
        let found = tx.optional::<KeyById>((row,)).await?;
        let found = found.ok_or(Fault::General(kit_errors::GeneralError::NotFound))?;
        let person = id(found.0, StaffId::from_bytes)?;
        standing(tx, &[by], Some(person)).await?;
        let sessions = tx.all::<SessionsOfKey>((row,)).await?;
        let sessions: Vec<RowId> = sessions.into_iter().map(|(session,)| session).collect();
        match tx.optional::<EndOneKey>((row,)).await? {
            Some((word,)) if word == "ok" => {
                // The database has ended them with the key; this tells of each.
                tx.all::<EndSessions>((&sessions,)).await?;
                for session in sessions {
                    let session = id(session, kit_ids::SessionId::from_bytes)?;
                    session_ended(tx, (person, session), "key_ended").await?;
                }
                key_changed(tx, (person, request.key_id), "ended").await?;
            }
            Some((word,)) if word == "two" => return Err(StaffError::TwoKeysNeeded.into()),
            Some((word,)) if word == "gone" => return Err(StaffError::KeyNotAccepted.into()),
            _ => return Err(Fault::Damaged),
        }
        let keys = tx.all::<KeysOfPerson>((staff_row(person),)).await?;
        let ended = keys.iter().find(|key| key.0 == row).ok_or(Fault::Damaged)?;
        Ok(EndKeyResponse {
            key: key_view(person, ended)?,
        })
    }
}
