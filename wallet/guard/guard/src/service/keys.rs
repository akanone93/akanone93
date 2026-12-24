// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys of persons: entered only with an enrolment that the guard checks itself, ended at
//! once, and the reports that start a quiet period.

use deadpool_postgres::Transaction;
use proofs::{
    Enrolled, Hash, Instant, PartyId, PersonKey, PhoneAdd, PinWay, RowKey, RowValue, SignedBytes,
    Word as _,
};
use tokio_postgres::types::ToSql;

use super::{Clock, Guard, Operation, Signer, within};
use crate::home::{Desk, UsedStatement};
use crate::people::{self, Register};
use crate::policy::{CapKind, CapOf, Policy};
use crate::refusal::GuardError;
use crate::request::{Confirmation, ConfirmationMethod};
use crate::store::journal::{self, Pack, Unpack};
use crate::store::{self, Fault, maybe, millis, run};
use crate::time::{HOUR, before};

/// The keys of one phone with the evidence of its enrolment (`contracts/proofs.md` §2.3).
#[derive(Clone)]
pub struct Enrolment {
    /// Whose phone it is.
    pub party: PartyId,
    /// The phone key, an uncompressed point of P-256.
    pub phone_key: Vec<u8>,
    /// The approval key, where the phone has one.
    pub approval_key: Option<Vec<u8>>,
    /// The confirmation of the act `phone_add` with the PIN.
    pub confirmation: Confirmation,
}

/// A key as its enrolment proves it, checked now.
pub(super) struct Verified {
    pub(super) kind: &'static str,
    pub(super) public: Vec<u8>,
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// Checks the enrolment of one key again, as it was checked when it came: `releases` are all
    /// that were ever approved until then.
    pub(super) fn verified(
        &self,
        proof: &[u8],
        thumbprint: &str,
        releases: &proofs::Releases,
    ) -> Option<Verified> {
        let (at, enrolment) = unpack(&mut Unpack(proof)).ok()?;
        let keys = keys_of(&self.home.cell, &enrolment).ok()?;
        self.enrolled(releases, &enrolment, &keys, at).ok()?;
        if keys.phone.thumbprint().write() == thumbprint {
            let public = enrolment.phone_key;
            return Some(Verified {
                kind: "phone",
                public,
            });
        }
        let public = enrolment.approval_key?;
        (keys.approval?.thumbprint().write() == thumbprint).then_some(Verified {
            kind: "approval",
            public,
        })
    }
}

const REFUSED: GuardError = GuardError::EnrolmentInvalid;

struct Keys {
    phone: PersonKey,
    approval: Option<PersonKey>,
    /// Hash of the signed bytes: the same enrolment again is told by it.
    signed: Hash,
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// Enters the keys of a phone. A new key starts quiet; no key of anyone is ended by it.
    ///
    /// # Errors
    /// `ENROLMENT_INVALID`; `EVIDENCE_INVALID` for a wrong caller; `GUARD_UNAVAILABLE`.
    pub async fn register_key(
        &self,
        caller: &str,
        enrolment: &Enrolment,
    ) -> Result<(), GuardError> {
        within(async move {
            self.may(Operation::RegisterKey, caller)?;
            let keys = keys_of(&self.home.cell, enrolment)?;
            let mut client = self.pool.get().await.map_err(Fault::from)?;
            let (transaction, now) = self.adding(caller, &mut client).await?;
            if entered(&transaction, enrolment, &keys).await? {
                return Ok(());
            }
            let stops = store::registers::stops(&*transaction, now).await?;
            let releases = store::registers::releases(&*transaction, &stops, now).await?;
            let used = self.enrolled(&releases, enrolment, &keys, now)?;
            let policy = store::registers::policy(&*transaction, now).await?;
            let waiting = waiting(&transaction, &policy, now).await?;
            insert(&transaction, enrolment, &keys, (now, waiting)).await?;
            spend(&transaction, &used, &keys).await?;
            self.seal(&*transaction, true).await?;
            transaction.commit().await.map_err(Fault::from)?;
            Ok(())
        })
        .await
    }

    /// Ends a key at once, also one that has not arrived yet. Nothing is asked but the caller.
    ///
    /// # Errors
    /// `EVIDENCE_INVALID` for a wrong caller; `GUARD_UNAVAILABLE`.
    pub async fn end_key(&self, caller: &str, thumbprint: Hash) -> Result<(), GuardError> {
        within(async move {
            self.may(Operation::EndKey, caller)?;
            let mut client = self.pool.get().await.map_err(Fault::from)?;
            let (transaction, now) = self.taking(&mut client).await?;
            let query = "SELECT guard.put_ended_key($1, $2)";
            let values: [&(dyn ToSql + Sync); 2] = [&thumbprint.write(), &millis(now)?];
            let row = maybe(&*transaction, query, &values).await?.ok_or(Fault)?;
            if row.try_get(0).map_err(Fault::from)? {
                let name = thumbprint.write();
                journal::note(&*transaction, "ended_key", &name, &Pack::default()).await?;
                self.seal(&*transaction, false).await?;
            }
            transaction.commit().await.map_err(Fault::from)?;
            Ok(())
        })
        .await
    }

    /// A PIN was set. After a recovery the person is quiet again.
    ///
    /// # Errors
    /// `EVIDENCE_INVALID` for a wrong caller; `GUARD_UNAVAILABLE`.
    pub async fn report_pin_set(
        &self,
        caller: &str,
        party: &PartyId,
        set_at: Instant,
        way: PinWay,
    ) -> Result<(), GuardError> {
        within(async move {
            self.may(Operation::ReportPinSet, caller)?;
            if way != PinWay::Recovered {
                return Ok(());
            }
            self.quiet(party, "pin", set_at).await
        })
        .await
    }

    /// The phone number of a person was changed. A report only holds back, so it is taken from
    /// its caller as it is.
    ///
    /// # Errors
    /// `EVIDENCE_INVALID` for a wrong caller; `GUARD_UNAVAILABLE`.
    pub async fn report_phone_change(
        &self,
        caller: &str,
        party: &PartyId,
        changed_at: Instant,
    ) -> Result<(), GuardError> {
        within(async move {
            self.may(Operation::ReportPhoneChange, caller)?;
            self.quiet(party, "phone", changed_at).await
        })
        .await
    }

    /// One event starts one period, from when the guard has learned of it.
    async fn quiet(&self, party: &PartyId, cause: &str, event: Instant) -> Result<(), GuardError> {
        within(async move {
            let mut client = self.pool.get().await.map_err(Fault::from)?;
            let (transaction, now) = self.taking(&mut client).await?;
            let query = "SELECT guard.put_quiet($1, $2, $3, $4)";
            let values: [&(dyn ToSql + Sync); 4] =
                [&party.write(), &cause, &millis(event)?, &millis(now)?];
            let row = maybe(&*transaction, query, &values).await?.ok_or(Fault)?;
            if row.try_get(0).map_err(Fault::from)? {
                let proof = Pack::default().at(now);
                journal::note(&*transaction, "quiet", &party.write(), &proof).await?;
                self.seal(&*transaction, false).await?;
            }
            transaction.commit().await.map_err(Fault::from)?;
            Ok(())
        })
        .await
    }
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// Checks the confirmation with the two keys that it names, and gives what it has used.
    fn enrolled(
        &self,
        releases: &proofs::Releases,
        enrolment: &Enrolment,
        keys: &Keys,
        now: Instant,
    ) -> Result<(Vec<UsedStatement>, String, Hash), GuardError> {
        let confirmation = &enrolment.confirmation;
        let content = people::read(confirmation).map_err(|_| REFUSED)?;
        let Some(RowValue::Text(model)) = content.row(RowKey::Phone) else {
            return Err(REFUSED);
        };
        let facts = PhoneAdd {
            model: model.clone(),
            phone_key: keys.phone.thumbprint(),
            approval_key: keys.approval.as_ref().map(PersonKey::thumbprint),
            first_envelope: content.hash(),
        };
        let register = Register {
            keys: &people::KnownKeys::new(),
            releases,
        };
        let person = Enrolled {
            person: enrolment.party.clone(),
            phone_key: Some(keys.phone.clone()),
            approval_key: keys.approval.clone(),
        };
        let mut desk = Desk::new(&self.home, now);
        let (proven, _) = people::check(&mut desk, register, confirmation, &person, facts)
            .map_err(|_| REFUSED)?;
        Ok((desk.used, proven.reference.write(), proven.hash))
    }
}

fn keys_of(cell: &proofs::CellId, enrolment: &Enrolment) -> Result<Keys, GuardError> {
    let confirmation = &enrolment.confirmation;
    let phone = PersonKey::new(&enrolment.phone_key).map_err(|_| REFUSED)?;
    let approval = match &enrolment.approval_key {
        Some(key) => Some(PersonKey::new(key).map_err(|_| REFUSED)?),
        None => None,
    };
    let two = approval
        .as_ref()
        .is_none_or(|key| key.thumbprint() != phone.thumbprint());
    let by_pin = confirmation.method == ConfirmationMethod::Pin
        && confirmation.key == Some(phone.thumbprint());
    if !two || !by_pin {
        return Err(REFUSED);
    }
    let (content, shown) = (&confirmation.content, &confirmation.shown);
    let signed = SignedBytes::new(cell, content.as_bytes(), shown.as_bytes()).hash();
    Ok(Keys {
        phone,
        approval,
        signed,
    })
}

/// Whether exactly this enrolment is in the register and its keys still count. Any other use of
/// one of its keys is refused.
async fn entered(
    transaction: &Transaction<'_>,
    enrolment: &Enrolment,
    keys: &Keys,
) -> Result<bool, GuardError> {
    let approval = keys.approval.as_ref().map(PersonKey::thumbprint);
    let named: Vec<String> = [Some(keys.phone.thumbprint()), approval]
        .into_iter()
        .flatten()
        .map(|key| key.write())
        .collect();
    let query = "SELECT count(*) FILTER (WHERE k.party_id = $2 AND k.enrolment = $3 \
                 AND NOT k.ended), count(*), \
                 (SELECT count(*) FROM guard.ended_key WHERE thumbprint = ANY($1)) \
                 FROM guard.approval_key k WHERE k.thumbprint = ANY($1)";
    let values: [&(dyn ToSql + Sync); 3] = [
        &named,
        &enrolment.party.write(),
        &keys.signed.as_bytes().as_slice(),
    ];
    let row = maybe(&**transaction, query, &values).await?.ok_or(Fault)?;
    let (same, any, ended): (i64, i64, i64) = (
        row.try_get(0).map_err(Fault::from)?,
        row.try_get(1).map_err(Fault::from)?,
        row.try_get(2).map_err(Fault::from)?,
    );
    let all = i64::try_from(named.len()).map_err(|_| Fault)?;
    match (same, any, ended) {
        (same, _, 0) if same == all => Ok(true),
        (_, 0, 0) => Ok(false),
        _ => Err(REFUSED),
    }
}

/// Whether this key stands in the waiting list: more phones in an hour than the cap. Then every
/// key of the hour waits. Without the cap every new key waits.
async fn waiting(
    transaction: &Transaction<'_>,
    policy: &Policy,
    now: Instant,
) -> Result<bool, Fault> {
    let most = policy
        .content
        .caps(CapKind::NewKeysHour, CapOf::All)
        .map(|cap| cap.value.number())
        .min()
        .unwrap_or(0);
    let since = millis(before(now, HOUR))?;
    let query = "SELECT count(*) FROM guard.approval_key WHERE kind = 'phone' AND added_at > $1";
    let row = maybe(&**transaction, query, &[&since])
        .await?
        .ok_or(Fault)?;
    let held: i64 = row.try_get(0)?;
    let waits = u64::try_from(held).map_err(|_| Fault)? >= most;
    if waits {
        run(&**transaction, "SELECT guard.wait_keys($1)", &[&since]).await?;
        let proof = Pack::default().at(before(now, HOUR));
        journal::note(&**transaction, "waiting", "hour", &proof).await?;
    }
    Ok(waits)
}

async fn insert(
    transaction: &Transaction<'_>,
    enrolment: &Enrolment,
    keys: &Keys,
    (now, waiting): (Instant, bool),
) -> Result<(), Fault> {
    let query = "SELECT guard.put_key($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)";
    let phone = (&keys.phone, "phone", &enrolment.phone_key);
    let approval = keys.approval.as_ref().zip(enrolment.approval_key.as_ref());
    let approval = approval.map(|(key, public)| (key, "approval", public));
    let confirmation = &enrolment.confirmation;
    for (key, kind, public) in std::iter::once(phone).chain(approval) {
        let values: [&(dyn ToSql + Sync); 10] = [
            &key.thumbprint().write(),
            &enrolment.party.write(),
            &kind,
            public,
            &millis(now)?,
            &waiting,
            &keys.signed.as_bytes().as_slice(),
            &confirmation.content,
            &confirmation.shown,
            &confirmation.pin_proof,
        ];
        run(&**transaction, query, &values).await?;
        let (thumb, party) = (key.thumbprint().write(), enrolment.party.write());
        let name = format!("{thumb} {party} {}", now.as_millis());
        journal::note(&**transaction, "approval_key", &name, &pack(enrolment, now)).await?;
    }
    Ok(())
}

/// The whole enrolment with its moment: all that is needed to check it again.
fn pack(enrolment: &Enrolment, now: Instant) -> Pack {
    let one = &enrolment.confirmation;
    Pack::default()
        .at(now)
        .text(&enrolment.party.write())
        .bytes(&enrolment.phone_key)
        .maybe(enrolment.approval_key.as_deref())
        .text(&one.content)
        .text(&one.shown)
        .bytes(one.challenge.as_bytes())
        .maybe(one.signature.as_ref().map(<[u8; 64]>::as_slice))
        .text(one.device.as_str())
        .maybe(one.pin_proof.as_deref().map(str::as_bytes))
}

fn unpack(proof: &mut Unpack<'_>) -> Result<(Instant, Enrolment), Fault> {
    let now = proof.at()?;
    let party = PartyId::read(&proof.text()?).map_err(|_| Fault)?;
    let phone_key = proof.vec()?;
    let approval_key = proof.maybe()?.map(<[u8]>::to_vec);
    let (content, shown, challenge) = (proof.text()?, proof.text()?, proof.hash()?);
    let signature = proof.maybe()?.map(<[u8; 64]>::try_from).transpose();
    let device = proof.word()?;
    let pin = proof
        .maybe()?
        .map(|bytes| String::from_utf8(bytes.to_vec()));
    let confirmation = Confirmation {
        method: ConfirmationMethod::Pin,
        content,
        shown,
        challenge,
        signature: signature.map_err(|_| Fault)?,
        key: Some(PersonKey::new(&phone_key).map_err(|_| Fault)?.thumbprint()),
        device,
        pin_proof: pin.transpose().map_err(|_| Fault)?,
        to_name: None,
    };
    let enrolment = Enrolment {
        party,
        phone_key,
        approval_key,
        confirmation,
    };
    Ok((now, enrolment))
}

/// The confirmation and the PIN proof count once.
async fn spend(
    transaction: &Transaction<'_>,
    (statements, reference, hash): &(Vec<UsedStatement>, String, Hash),
    keys: &Keys,
) -> Result<(), GuardError> {
    let query = "INSERT INTO guard.consent (reference, hash, most_count, used_amount, \
                 used_count) VALUES ($1, $2, 1, 0, 1) ON CONFLICT (reference) DO NOTHING";
    let values: [&(dyn ToSql + Sync); 2] = [reference, &hash.as_bytes().as_slice()];
    if run(&**transaction, query, &values).await? == 0 {
        return Err(REFUSED);
    }
    let part = format!("key {}", keys.phone.thumbprint().write());
    for one in statements {
        let query = "INSERT INTO guard.statement_used (issuer, id, hash, part) \
                     VALUES ($1, $2, $3, $4) ON CONFLICT (issuer, id) DO NOTHING";
        let values: [&(dyn ToSql + Sync); 4] = [&one.issuer, &one.id, &one.hash.as_slice(), &part];
        if run(&**transaction, query, &values).await? == 0 {
            return Err(REFUSED);
        }
    }
    Ok(())
}
