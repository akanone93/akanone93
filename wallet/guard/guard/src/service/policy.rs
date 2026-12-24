// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The policy of the guard: proposed by one person, signed by a second, stopped by the objection
//! of any one. What loosens waits; what only tightens acts at once.

use deadpool_postgres::Transaction;
use proofs::{Effect, Hash, Instant, StaffContent, StaffKind, Text};
use tokio_postgres::types::ToSql;

use super::proven::{Proven, Version};
use super::{Clock, Guard, Operation, Signer, within};
use crate::policy::PolicyContent;
use crate::policy::bounds::{hold, loosens};
use crate::refusal::GuardError;
use crate::request::StaffSignature;
use crate::staff::ceremony::Place;
use crate::staff::{GUARD_GROUP, Right, StaffList, When};
use crate::store::journal::{self, Pack};
use crate::store::{self, Fault, maybe, millis, run};
use crate::time::after;

const REFUSED: GuardError = GuardError::PolicyRefused;
const PERMISSION: &str = "wallet.guard.policy";

/// The name under which a version of the policy is signed.
#[must_use]
pub fn policy_reference(version: u32) -> String {
    format!("guard_policy_{version}")
}

/// One signature of an administrator of the guard that was found genuine.
pub(super) struct Administrator {
    staff: String,
    content: StaffContent,
}

impl Administrator {
    /// Whether this signature is the objection to this version with this content.
    pub(super) fn objects_to(&self, version: u32, content: &str) -> bool {
        let stated = &self.content;
        stated.op.as_str() == "guard.ObjectPolicy"
            && stated.reference.as_str() == policy_reference(version)
            && stated.effect == Effect::Tightens
            && stated.compare(content.as_bytes()).is_ok()
    }
}

/// The versions of the register, as a new one is judged against them.
struct Versions {
    next: u32,
    /// The first that nobody has objected to: the measure of the bounds.
    first: Option<PolicyContent>,
    /// The one that acts now.
    acting: Option<PolicyContent>,
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// Keeps a new policy with the signature of the person who has prepared it. Gives the number
    /// that it was signed for.
    ///
    /// # Errors
    /// `POLICY_REFUSED` outside the bounds or without a genuine signature; `EVIDENCE_INVALID` for
    /// a wrong caller; `GUARD_UNAVAILABLE`.
    pub async fn propose_policy(
        &self,
        caller: &str,
        content: &str,
        signature: &StaffSignature,
    ) -> Result<u32, GuardError> {
        within(async move {
            self.may(Operation::ProposePolicy, caller)?;
            let proposed = PolicyContent::read(content).ok_or(REFUSED)?;
            let mut client = self.pool.get().await.map_err(Fault::from)?;
            let (transaction, now) = self.adding(caller, &mut client).await?;
            let signer = self.signing(&transaction, signature, now).await?;
            let versions = versions(&transaction, now).await?;
            judge(&versions, &proposed, content, &signer.content)?;
            let query = "SELECT guard.put_proposal($1, $2, $3, $4, $5, $6, $7, $8, $9)";
            let named = Hash::of(signature.content.as_bytes());
            let values: [&(dyn ToSql + Sync); 9] = [
                &named.as_bytes().as_slice(),
                &content,
                &signature.content,
                &signature.nonce.as_slice(),
                &signature.credential,
                &signature.authenticator_data,
                &signature.client_data_json,
                &signature.signature,
                &millis(now)?,
            ];
            run(&*transaction, query, &values).await?;
            transaction.commit().await.map_err(Fault::from)?;
            Ok(versions.next)
        })
        .await
    }

    /// The second signature, over the same content. The version acts at once if it only tightens,
    /// and after the waiting time of the policy in force if it loosens anything.
    ///
    /// # Errors
    /// As [`Guard::propose_policy`]; also where another version has taken the number.
    pub async fn sign_policy(
        &self,
        caller: &str,
        signature: &StaffSignature,
    ) -> Result<u32, GuardError> {
        within(async move {
            self.may(Operation::SignPolicy, caller)?;
            let named = Hash::of(signature.content.as_bytes());
            let mut client = self.pool.get().await.map_err(Fault::from)?;
            let (transaction, now) = self.adding(caller, &mut client).await?;
            let (content, first_signature) = proposal(&transaction, named).await?;
            let first = self.signing(&transaction, &first_signature, now).await?;
            let second = self.signing(&transaction, signature, now).await?;
            if first.staff == second.staff || first.content != second.content {
                return Err(REFUSED);
            }
            if let Some(version) =
                entered(&transaction, &content, &first.staff, &second.staff).await?
            {
                return Ok(version);
            }
            let proposed = PolicyContent::read(&content).ok_or(REFUSED)?;
            let versions = versions(&transaction, now).await?;
            let wait = judge(&versions, &proposed, &content, &second.content)?;
            let effective = wait.map_or(now, |wait| after(now, wait));
            let staff = [first.staff, second.staff];
            let row = (versions.next, content.as_str(), effective, wait.is_some());
            enter(&transaction, row, &staff).await?;
            let proof = Pack::default()
                .at(now)
                .text(&content)
                .signatures(&[first_signature, signature.clone()]);
            let name = versions.next.to_string();
            journal::note(&*transaction, "policy", &name, &proof).await?;
            self.seal(&*transaction, true).await?;
            transaction.commit().await.map_err(Fault::from)?;
            Ok(versions.next)
        })
        .await
    }

    /// The objection of one administrator to a version that does not act yet. It never acts.
    ///
    /// # Errors
    /// `POLICY_REFUSED`, also where the version acts already; `GUARD_UNAVAILABLE`.
    pub async fn object_policy(
        &self,
        caller: &str,
        version: u32,
        reason: &Text,
        signature: &StaffSignature,
    ) -> Result<(), GuardError> {
        within(async move {
        self.may(Operation::ObjectPolicy, caller)?;
        let mut client = self.pool.get().await.map_err(Fault::from)?;
        let (transaction, now) = self.taking(&mut client).await?;
        let signer = self.signing(&transaction, signature, now).await?;
        let number = i32::try_from(version).map_err(|_| REFUSED)?;
        let query = "SELECT p.content, p.loosens AND p.effective_at > $2, o.version IS NOT NULL \
                     FROM guard.policy p LEFT JOIN guard.policy_objection o USING (version) \
                     WHERE p.version = $1";
        let values: [&(dyn ToSql + Sync); 2] = [&number, &millis(now)?];
        let row = maybe(&*transaction, query, &values).await?.ok_or(REFUSED)?;
        let content: String = row.try_get(0).map_err(Fault::from)?;
        let pending: bool = row.try_get(1).map_err(Fault::from)?;
        let objected: bool = row.try_get(2).map_err(Fault::from)?;
        if !signer.objects_to(version, &content) {
            return Err(REFUSED);
        }
        if objected {
            return Ok(());
        }
        if !pending {
            return Err(REFUSED);
        }
        let query = "SELECT guard.put_objection($1, $2, $3, $4)";
        let values: [&(dyn ToSql + Sync); 4] =
            [&number, &signer.staff, &reason.as_str(), &millis(now)?];
        run(&*transaction, query, &values).await?;
        let proof = Pack::default().at(now).signature(signature);
        journal::note(&*transaction, "policy_objection", &version.to_string(), &proof).await?;
        self.seal(&*transaction, false).await?;
        transaction.commit().await.map_err(Fault::from)?;
        Ok(())
        })
        .await
    }

    /// The signature of an administrator, against the list that the chain proves.
    async fn signing(
        &self,
        transaction: &Transaction<'_>,
        signature: &StaffSignature,
        now: Instant,
    ) -> Result<Administrator, GuardError> {
        self.advance(&**transaction, &mut *self.proven.lock().await)
            .await?;
        let list = store::staff::load(&**transaction).await?;
        self.administrator(&list, signature, now)
    }

    /// A signature of a person who administers the guard and may sign policies.
    pub(super) fn administrator(
        &self,
        list: &StaffList,
        signature: &StaffSignature,
        now: Instant,
    ) -> Result<Administrator, GuardError> {
        let when = When {
            now,
            day_begins: self.home.day_begins(),
            origins: &self.home.origins,
        };
        let signed = list.check(signature, when).ok_or(REFUSED)?;
        let right = administers(list, &signed.staff, PERMISSION, when);
        if !right || signed.content.kind != StaffKind::Policy {
            return Err(REFUSED);
        }
        // Both signatures of a policy, and an objection, come from the safety console.
        if signed.place != Place::Console {
            return Err(REFUSED);
        }
        Ok(Administrator {
            staff: signed.staff,
            content: signed.content,
        })
    }

    /// A version again, as it was judged when it came: from when it acts and whether it loosens.
    pub(super) fn judged(
        &self,
        proven: &Proven,
        content: &str,
        (first, second): (&StaffSignature, &StaffSignature),
        now: Instant,
    ) -> Option<(Instant, bool)> {
        let first = self.administrator(&proven.staff, first, now).ok()?;
        let second = self.administrator(&proven.staff, second, now).ok()?;
        if first.staff == second.staff || first.content != second.content {
            return None;
        }
        let standing = |one: &&Version| !one.objected;
        let read = |one: &Version| PolicyContent::read(&one.content);
        let versions = Versions {
            next: u32::try_from(proven.policies.len()).ok()?.checked_add(1)?,
            first: proven.policies.values().find(standing).and_then(read),
            acting: proven
                .policies
                .values()
                .rev()
                .filter(standing)
                .find(|one| !one.loosens || one.effective <= now)
                .and_then(read),
        };
        let proposed = PolicyContent::read(content)?;
        let wait = judge(&versions, &proposed, content, &second.content).ok()?;
        Some((wait.map_or(now, |wait| after(now, wait)), wait.is_some()))
    }
}

/// Checks a version against the bounds and against what was signed. Gives how long it waits;
/// nothing if it acts at once.
fn judge(
    versions: &Versions,
    proposed: &PolicyContent,
    content: &str,
    signed: &StaffContent,
) -> Result<Option<u64>, GuardError> {
    let loosening = versions
        .acting
        .as_ref()
        .is_none_or(|acting| loosens(proposed, acting));
    let fits = hold(proposed, versions.first.as_ref())
        && signed.op.as_str() == "guard.SignPolicy"
        && signed.reference.as_str() == policy_reference(versions.next)
        && (signed.effect == Effect::Loosens) == loosening
        && signed.compare(content.as_bytes()).is_ok();
    if !fits {
        return Err(REFUSED);
    }
    let wait = versions
        .acting
        .as_ref()
        .map_or(proposed.loosen_wait, |acting| acting.loosen_wait);
    Ok(loosening.then_some(wait))
}

async fn versions(transaction: &Transaction<'_>, now: Instant) -> Result<Versions, GuardError> {
    let query = "SELECT coalesce(max(version), 0) + 1 FROM guard.policy";
    let row = maybe(&**transaction, query, &[]).await?.ok_or(Fault)?;
    let next: i32 = row.try_get(0).map_err(Fault::from)?;
    let query = "SELECT content FROM guard.policy p WHERE NOT EXISTS (\
                 SELECT FROM guard.policy_objection o WHERE o.version = p.version) \
                 ORDER BY version LIMIT 1";
    let first = match maybe(&**transaction, query, &[]).await? {
        Some(row) => {
            let content: &str = row.try_get(0).map_err(Fault::from)?;
            Some(PolicyContent::read(content).ok_or(Fault)?)
        }
        None => None,
    };
    let acting = store::registers::acting(&**transaction, now).await?;
    Ok(Versions {
        next: u32::try_from(next).map_err(|_| Fault)?,
        first,
        acting: acting.map(|policy| policy.content),
    })
}

/// The proposal whose first signature is over this content of the staff.
async fn proposal(
    transaction: &Transaction<'_>,
    signed: Hash,
) -> Result<(String, StaffSignature), GuardError> {
    let query = "SELECT content, statement, nonce, credential, authenticator_data, \
                 client_data_json, signature FROM guard.policy_proposal WHERE signed = $1";
    let values: [&(dyn ToSql + Sync); 1] = [&signed.as_bytes().as_slice()];
    let row = maybe(&**transaction, query, &values)
        .await?
        .ok_or(REFUSED)?;
    let text = |place: usize| row.try_get::<_, String>(place).map_err(Fault::from);
    let bytes = |place: usize| row.try_get::<_, Vec<u8>>(place).map_err(Fault::from);
    let signature = StaffSignature {
        content: text(1)?,
        nonce: <[u8; 32]>::try_from(bytes(2)?).map_err(|_| Fault)?,
        credential: bytes(3)?,
        authenticator_data: bytes(4)?,
        client_data_json: bytes(5)?,
        signature: bytes(6)?,
    };
    Ok((text(0)?, signature))
}

/// The version that these two persons have entered with this content, if it is the latest.
async fn entered(
    transaction: &Transaction<'_>,
    content: &str,
    first: &str,
    second: &str,
) -> Result<Option<u32>, GuardError> {
    let query = "SELECT p.version FROM guard.policy p WHERE p.content = $1 \
                 AND p.version = (SELECT max(version) FROM guard.policy) \
                 AND (SELECT count(*) FROM guard.policy_signature s \
                 WHERE s.version = p.version AND s.staff IN ($2, $3)) = 2";
    let values: [&(dyn ToSql + Sync); 3] = [&content, &first, &second];
    let Some(row) = maybe(&**transaction, query, &values).await? else {
        return Ok(None);
    };
    let version: i32 = row.try_get(0).map_err(Fault::from)?;
    Ok(Some(u32::try_from(version).map_err(|_| Fault)?))
}

async fn enter(
    transaction: &Transaction<'_>,
    (version, content, effective, loosens): (u32, &str, Instant, bool),
    staff: &[String; 2],
) -> Result<(), Fault> {
    let version = i32::try_from(version).map_err(|_| Fault)?;
    let query = "SELECT guard.put_policy($1, $2, $3, $4, $5, $6, $7)";
    let digest = Hash::of(content.as_bytes());
    let [first, second] = staff;
    let values: [&(dyn ToSql + Sync); 7] = [
        &version,
        &content,
        &digest.as_bytes().as_slice(),
        &millis(effective)?,
        &loosens,
        first,
        second,
    ];
    run(&**transaction, query, &values).await?;
    Ok(())
}

/// Whether the person administers the guard and has this permission now.
fn administers(list: &StaffList, staff: &str, permission: &str, when: When<'_>) -> bool {
    let group = Right::Group(GUARD_GROUP.to_owned());
    let right = Right::Permission(permission.to_owned());
    list.may(staff, &group, when) && list.may(staff, &right, when)
}
