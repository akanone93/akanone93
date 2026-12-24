// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `guard.ApplyStaffKeys`: the list of a key ceremony with two custodians, then single entries
//! with the signatures that their kind asks for.

use deadpool_postgres::Transaction;
use proofs::{Date, Hash, Instant, StaffContent, StaffId, StaffKeys, Statement, Word as _};
use tokio_postgres::types::ToSql;

use super::{Clock, Guard, Operation, Signer, within};
use crate::refusal::GuardError;
use crate::staff::entries::{EntryKind, StaffEntry, Taking, take_ceremony};
use crate::staff::{StaffList, When};
use crate::store::journal::{self, Pack, Unpack};
use crate::store::{self, Fault, maybe, millis, run};
use crate::time::DAY;

const REFUSED: GuardError = GuardError::EvidenceInvalid;

impl<S: Signer, C: Clock> Guard<S, C> {
    /// Takes the list of the key ceremony: the same payload, signed once by each custodian. It
    /// brings only the first keys, so a register that already holds keys takes no other list.
    ///
    /// # Errors
    /// `EVIDENCE_INVALID`; `GUARD_UNAVAILABLE`.
    pub async fn apply_ceremony(
        &self,
        caller: &str,
        first: &str,
        second: &str,
    ) -> Result<(), GuardError> {
        within(async move {
            self.may(Operation::ApplyStaffKeys, caller)?;
            let mut client = self.pool.get().await.map_err(Fault::from)?;
            let (transaction, now) = self.adding(caller, &mut client).await?;
            let custodians = &self.home.custodians;
            let desk = crate::home::Desk::new(&self.home, now);
            let other = Statement::received(second.to_owned());
            let unused = Statement::received(first.to_owned())
                .verify_both::<StaffKeys>(
                    &other,
                    &desk.expected(&custodians.identity),
                    &custodians.keys,
                )
                .map_err(|_| REFUSED)?;
            let entry = unused.entry();
            let list = unused.use_once(entry.entered()).map_err(|_| REFUSED)?;
            let payload = list.payload_hash();
            if taken(&transaction, list.body().n, payload).await? {
                return Ok(());
            }
            let before = store::staff::load(&*transaction).await?;
            if !before.credentials.is_empty() {
                return Err(REFUSED);
            }
            list.follows(None).map_err(|_| REFUSED)?;
            let mut after = before.clone();
            take_ceremony(&mut after, list.body(), now).ok_or(REFUSED)?;
            store::staff::save(&*transaction, &before, &after).await?;
            let query = "SELECT guard.put_ceremony($1, $2)";
            let n = store::signed(list.body().n)?;
            let values: [&(dyn ToSql + Sync); 2] = [&n, &payload.as_bytes().as_slice()];
            run(&*transaction, query, &values).await?;
            let proof = Pack::default().at(now).text(first).text(second);
            journal::note(&*transaction, "staff_ceremony", &n.to_string(), &proof).await?;
            self.seal(&*transaction, true).await?;
            transaction.commit().await.map_err(Fault::from)?;
            Ok(())
        })
        .await
    }

    /// Takes entries of the staff key list, all or none. An entry that was taken before changes
    /// nothing, so what has ended does not return.
    ///
    /// # Errors
    /// `EVIDENCE_INVALID`; `GUARD_UNAVAILABLE`.
    pub async fn apply_staff_keys(
        &self,
        caller: &str,
        entries: &[StaffEntry],
    ) -> Result<(), GuardError> {
        within(async move {
            self.may(Operation::ApplyStaffKeys, caller)?;
            let ends = |entry: &StaffEntry| {
                matches!(
                    entry.kind,
                    EntryKind::KeyEnd | EntryKind::AssignmentEnd | EntryKind::PersonEnd
                )
            };
            let mut client = self.pool.get().await.map_err(Fault::from)?;
            let (transaction, now) = if entries.iter().all(ends) {
                self.taking(&mut client).await?
            } else {
                self.adding(caller, &mut client).await?
            };
            let wait = store::registers::acting(&*transaction, now)
                .await?
                .map_or(DAY, |policy| policy.content.loosen_wait);
            let when = When {
                now,
                day_begins: self.home.day_begins(),
                origins: &self.home.origins,
            };
            self.advance(&*transaction, &mut *self.proven.lock().await)
                .await?;
            let before = store::staff::load(&*transaction).await?;
            let mut after = before.clone();
            let mut taking = Taking::new(when, wait);
            let mut taken = Vec::new();
            for entry in entries {
                if take(&transaction, &mut taking, &mut after, entry, now).await? {
                    taken.push(entry);
                }
            }
            store::staff::save(&*transaction, &before, &after).await?;
            if !taken.is_empty() {
                let many = u64::try_from(taken.len()).map_err(|_| Fault)?;
                let start = Pack::default().at(now).number(wait).number(many);
                let proof = taken.into_iter().fold(start, pack);
                journal::note(&*transaction, "staff_entry", "entries", &proof).await?;
                self.seal(&*transaction, !entries.iter().all(ends)).await?;
            }
            transaction.commit().await.map_err(Fault::from)?;
            Ok(())
        })
        .await
    }
}

/// Whether this list of a ceremony was taken before. Another one under its number is refused.
async fn taken(transaction: &Transaction<'_>, n: u64, payload: Hash) -> Result<bool, GuardError> {
    let query = "SELECT payload FROM guard.staff_ceremony WHERE n = $1";
    let row = maybe(&**transaction, query, &[&store::signed(n)?]).await?;
    let Some(row) = row else {
        return Ok(false);
    };
    let held: &[u8] = row.try_get(0).map_err(Fault::from)?;
    if store::hash(held)? == payload {
        Ok(true)
    } else {
        Err(REFUSED)
    }
}

async fn take(
    transaction: &Transaction<'_>,
    taking: &mut Taking<'_>,
    list: &mut StaffList,
    entry: &StaffEntry,
    now: Instant,
) -> Result<bool, GuardError> {
    let signature = entry.signatures.first().ok_or(REFUSED)?;
    let content = StaffContent::read(signature.content.as_bytes()).map_err(|_| REFUSED)?;
    // What the signatures are for, not what stands beside them.
    let complete = entry.complete().map_err(|_| REFUSED)?;
    content.compare(complete.as_bytes()).map_err(|_| REFUSED)?;
    let hash = Hash::of(signature.content.as_bytes());
    let query = "SELECT 1 FROM guard.staff_content WHERE hash = $1";
    let values: [&(dyn ToSql + Sync); 1] = [&hash.as_bytes().as_slice()];
    if maybe(&**transaction, query, &values).await?.is_some() {
        return Ok(false);
    }
    let staff = entry.staff.write();
    for (kind, name) in named(entry) {
        match entry.kind {
            EntryKind::Assignment => {
                let query = "SELECT 1 FROM guard.staff_withdrawn \
                             WHERE staff = $1 AND kind = $2 AND name = $3 AND at >= $4";
                let since = millis(content.not_before)?;
                let values: [&(dyn ToSql + Sync); 4] = [&staff, &kind, &name, &since];
                if maybe(&**transaction, query, &values).await?.is_some() {
                    return Err(REFUSED);
                }
            }
            EntryKind::AssignmentEnd => {
                let query = "SELECT guard.put_withdrawn($1, $2, $3, $4)";
                let values: [&(dyn ToSql + Sync); 4] = [&staff, &kind, &name, &millis(now)?];
                run(&**transaction, query, &values).await?;
            }
            _ => {}
        }
    }
    taking.take(list, entry).ok_or(REFUSED)?;
    let query = "SELECT guard.put_content($1)";
    run(&**transaction, query, &values).await?;
    Ok(true)
}

/// The rights and the group that an entry names, each with its sort.
pub(super) fn named(entry: &StaffEntry) -> impl Iterator<Item = (&'static str, &str)> {
    let rights = entry
        .rights
        .iter()
        .map(|name| ("permission", name.as_str()));
    let group = entry.group.iter().map(|name| ("group", name.as_str()));
    rights.chain(group)
}

const KINDS: [EntryKind; 6] = [
    EntryKind::FirstKey,
    EntryKind::FurtherKey,
    EntryKind::Assignment,
    EntryKind::KeyEnd,
    EntryKind::AssignmentEnd,
    EntryKind::PersonEnd,
];

fn pack(into: Pack, entry: &StaffEntry) -> Pack {
    let kind = KINDS.iter().position(|kind| *kind == entry.kind);
    let day = |day: Option<Date>| day.map(|day| day.write());
    let (first, last) = (day(entry.first_day), day(entry.last_day));
    into.number(
        kind.and_then(|kind| u64::try_from(kind).ok())
            .unwrap_or(u64::MAX),
    )
    .text(&entry.staff.write())
    .maybe(entry.credential.as_deref())
    .maybe(entry.public_key.as_deref())
    .text(&entry.rights.join(" "))
    .maybe(entry.group.as_deref().map(str::as_bytes))
    .maybe(first.as_deref().map(str::as_bytes))
    .maybe(last.as_deref().map(str::as_bytes))
    .signatures(&entry.signatures)
}

pub(super) fn unpack(proof: &mut Unpack<'_>) -> Result<StaffEntry, Fault> {
    let kind = usize::try_from(proof.number()?).map_err(|_| Fault)?;
    let kind = *KINDS.get(kind).ok_or(Fault)?;
    let staff = StaffId::read(&proof.text()?).map_err(|_| Fault)?;
    let credential = proof.maybe()?.map(<[u8]>::to_vec);
    let public_key = proof.maybe()?.map(<[u8]>::to_vec);
    let rights = proof.text()?;
    let text = |bytes: Option<&[u8]>| {
        let text = bytes.map(|bytes| core::str::from_utf8(bytes).map_err(|_| Fault));
        text.transpose().map(|text| text.map(str::to_owned))
    };
    let group = text(proof.maybe()?)?;
    let day = |text: Option<String>| {
        let day = text.map(|text| Date::read(&text).map_err(|_| Fault));
        day.transpose()
    };
    Ok(StaffEntry {
        kind,
        staff,
        credential,
        public_key,
        rights: rights.split_whitespace().map(str::to_owned).collect(),
        group,
        first_day: day(text(proof.maybe()?)?)?,
        last_day: day(text(proof.maybe()?)?)?,
        signatures: proof.signatures()?,
    })
}
