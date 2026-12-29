// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the registers hold, built from the chain of their proofs and never from their rows. Each
//! entry is checked again as it was checked when it came, the end of the chain carries the seal
//! of the guard, and a row that says something else is an alarm.

use std::collections::{BTreeMap, BTreeSet};

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use proofs::{Hash, Instant, Language, PersonKey, Release, Releases, Scope, Text, Word as _};
use tokio_postgres::GenericClient;

use super::keys::Verified;
use super::standing::{Held, wipe};
use super::{Clock, Guard, Signer};
use crate::decision::facts::Registers;
use crate::decision::order::Order;
use crate::decision::stops::Stops;
use crate::people::KeyKind;
use crate::policy::{Policy, PolicyContent};
use crate::refusal::{GuardError, RowName};
use crate::request::{Evidence, PermitRequest};
use crate::staff::StaffList;
use crate::store::{self, Fault, maybe, rows, run};
use crate::time::after;

mod replay;
mod tables;

/// One key as its enrolment says it.
pub(super) struct Entered {
    pub(super) n: u64,
    pub(super) party: String,
    pub(super) at: Instant,
    pub(super) proof: Hash,
}

/// A version of the policy as two administrators have signed it.
pub(super) struct Version {
    pub(super) content: String,
    pub(super) effective: Instant,
    pub(super) loosens: bool,
    pub(super) objected: bool,
}

/// The row of an order: statement, scope, restriction, level and end.
type StopRow = (String, String, String, Option<String>, Option<i64>);

/// The registers as the chain proves them, up to its entry `n`.
#[derive(Default)]
pub(super) struct Proven {
    pub(super) n: u64,
    pub(super) hash: [u8; 32],
    pub(super) sealed: u64,
    /// The last entry that added something: it must lie under the seal.
    pub(super) added: u64,
    pub(super) staff: StaffList,
    pub(super) ceremony: BTreeMap<u64, Hash>,
    pub(super) contents: BTreeSet<[u8; 32]>,
    pub(super) withdrawn: BTreeMap<(String, String, String), Instant>,
    pub(super) releases: BTreeMap<String, (Vec<String>, bool)>,
    pub(super) policies: BTreeMap<u32, Version>,
    pub(super) stops: BTreeMap<u64, StopRow>,
    pub(super) keys: BTreeMap<String, Entered>,
    pub(super) ended: BTreeSet<String>,
    /// The latest report about each person.
    pub(super) reported: BTreeMap<String, Instant>,
    /// Since when the latest key of each person is in the register.
    pub(super) added_keys: BTreeMap<String, Instant>,
    /// Keys that were added after this moment and before the number of the entry wait.
    pub(super) held: Vec<(Instant, u64)>,
    pub(super) mandates: BTreeMap<String, Entered>,
    pub(super) ended_mandates: BTreeSet<String>,
    pub(super) destinations: BTreeMap<String, Held>,
    pub(super) ended_destinations: BTreeSet<String>,
    /// Keys that a test has put down without their enrolment: sort and public key.
    #[cfg(test)]
    pub(super) fixtures: BTreeMap<String, (&'static str, Vec<u8>)>,
}

/// The alarm for a row that does not prove itself.
pub(super) fn unproven(register: &'static str, row: &str) -> GuardError {
    GuardError::Unproven {
        register,
        row: RowName::new(row),
    }
}

fn sealed_bytes(n: u64, hash: &[u8; 32]) -> Vec<u8> {
    [
        b"wallet-guard-register\0".as_slice(),
        &n.to_be_bytes(),
        hash,
    ]
    .concat()
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// Proves every register. An instance does this before it serves; every decision and every
    /// change that adds something does it again for what is new.
    ///
    /// # Errors
    /// `GUARD_UNAVAILABLE`, with the register and the row that do not prove themselves.
    pub async fn check_registers(&self) -> Result<(), GuardError> {
        super::within(async move {
            let mut client = self.pool.get().await?;
            let builder = client.build_transaction();
            let builder = builder.isolation_level(tokio_postgres::IsolationLevel::RepeatableRead);
            // The cache is held before the snapshot is taken: it is never ahead of it.
            let mut proven = self.proven.lock().await;
            let transaction = builder.read_only(true).start().await?;
            self.advance(&*transaction, &mut proven).await?;
            transaction.commit().await?;
            Ok(())
        })
        .await
    }

    /// Reads what is new in the chain, checks it, and compares the registers with it. Where
    /// something does not fit, all that was proven is dropped, and the next call meets the same.
    pub(super) async fn advance<D: GenericClient>(
        &self,
        client: &D,
        proven: &mut Proven,
    ) -> Result<(), GuardError> {
        let result = match self.extend(client, proven).await {
            Ok(()) => tables::compare(client, proven).await,
            Err(error) => Err(error),
        };
        if matches!(result, Err(GuardError::Unproven { .. })) {
            let (sealed, n) = (proven.sealed, proven.n);
            // What was seen once is not forgotten: a shorter chain stays refused.
            *proven = Proven {
                sealed,
                ..Proven::default()
            };
            proven.added = n;
        }
        result
    }

    async fn extend<D: GenericClient>(
        &self,
        client: &D,
        proven: &mut Proven,
    ) -> Result<(), GuardError> {
        if proven.n > 0 {
            let query = "SELECT hash FROM guard.journal WHERE n = $1";
            let row = maybe(client, query, &[&store::signed(proven.n)?]).await?;
            let same = match row {
                Some(row) => row.try_get::<_, &[u8]>(0)? == proven.hash,
                None => false,
            };
            if !same {
                return Err(unproven("journal", &proven.n.to_string()));
            }
        }
        let query = "SELECT n, signature FROM guard.seal";
        let seal = match maybe(client, query, &[]).await? {
            Some(row) => {
                let n: i64 = row.try_get(0)?;
                let signature: Vec<u8> = row.try_get(1)?;
                Some((store::unsigned(n)?, signature))
            }
            None => None,
        };
        let sealed = seal.as_ref().map_or(0, |seal| seal.0);
        if sealed < proven.sealed {
            return Err(unproven("seal", &sealed.to_string()));
        }
        // The proofs of keys are read when a key is used; here only their hashes.
        let query = "SELECT n, register, name, sha256(proof), \
                     CASE WHEN register IN ('approval_key', 'mandate') THEN NULL ELSE proof END, hash \
                     FROM guard.journal WHERE n > $1 ORDER BY n";
        let mut under_seal = (proven.n == sealed).then_some(proven.hash);
        for row in rows(client, query, &[&store::signed(proven.n)?]).await? {
            let mut entry = replay::Entry::read(&row)?;
            let linked = entry.links(&proven.hash);
            if proven.n.checked_add(1) != Some(entry.n) || !linked {
                return Err(unproven("journal", &entry.n.to_string()));
            }
            if entry.register == "destination" {
                let stored = entry.proof.as_deref().unwrap_or_default();
                entry.proof = self.unsealed(stored).await?;
            }
            let replayed = self.replay(proven, &entry);
            let adds = entry.adds();
            wipe(entry.proof.as_deref_mut().unwrap_or_default());
            replayed?;
            if adds? {
                proven.added = entry.n;
            }
            (proven.n, proven.hash) = (entry.n, entry.hash);
            if proven.n == sealed {
                under_seal = Some(proven.hash);
            }
        }
        self.sealed(proven, seal, under_seal)
    }

    /// The seal is over an entry of the chain, and nothing that adds something lies behind it.
    fn sealed(
        &self,
        proven: &mut Proven,
        seal: Option<(u64, Vec<u8>)>,
        under_seal: Option<[u8; 32]>,
    ) -> Result<(), GuardError> {
        if let Some((n, signature)) = seal {
            let key = UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &self.home.own_key);
            // An entry that was proven before under this seal needs no second look.
            let known = n == proven.sealed && under_seal.is_none() && n < proven.n;
            let genuine = known
                || under_seal
                    .is_some_and(|hash| key.verify(&sealed_bytes(n, &hash), &signature).is_ok());
            if !genuine {
                return Err(unproven("seal", &n.to_string()));
            }
            proven.sealed = n;
        }
        if proven.added > proven.sealed {
            return Err(unproven("journal", &proven.added.to_string()));
        }
        Ok(())
    }

    /// Seals the end of the chain within the transaction that has made it longer. What adds
    /// something needs the seal; what takes away is never held up by the key service.
    pub(super) async fn seal<D: GenericClient>(
        &self,
        client: &D,
        adds: bool,
    ) -> Result<(), GuardError> {
        let query = "SELECT n, hash FROM guard.journal ORDER BY n DESC LIMIT 1";
        let Some(row) = maybe(client, query, &[]).await? else {
            return Ok(());
        };
        let n: i64 = row.try_get(0)?;
        let hash = store::hash(row.try_get(1)?)?;
        let bytes = sealed_bytes(store::unsigned(n)?, hash.as_bytes());
        match self.signer.sign(&bytes).await {
            Some(signature) => {
                let query = "SELECT guard.put_seal($1, $2)";
                run(client, query, &[&n, &signature]).await?;
                Ok(())
            }
            None if adds => Err(GuardError::GuardUnavailable),
            None => Ok(()),
        }
    }
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// The registers for one decision, from one snapshot, each row proven.
    pub(super) async fn proven_registers(
        &self,
        client: &mut deadpool_postgres::Object,
        request: &PermitRequest,
        order: &Order,
        now: Instant,
    ) -> Result<Registers, GuardError> {
        let payer = order.party().map(proofs::Word::write);
        let builder = client.build_transaction();
        let builder = builder.isolation_level(tokio_postgres::IsolationLevel::RepeatableRead);
        let mut proven = self.proven.lock().await;
        let transaction = builder.read_only(true).start().await?;
        self.advance(&*transaction, &mut proven).await?;
        let named = request.evidence.iter().flat_map(|one| one.confirmations());
        let named: Vec<String> = named
            .filter_map(|one| one.key)
            .map(|key| key.write())
            .collect();
        // The number is read first: a change while the rest is read gives another number.
        let row = maybe(&*transaction, "SELECT version FROM guard.registers", &[]).await?;
        let version: i64 = row.ok_or(Fault)?.try_get(0)?;
        let policy = proven.policy(now)?;
        let quiet_period = policy.content.quiet_period;
        let (keys, quiet) =
            store::registers::keys(&*transaction, request, payer.clone(), quiet_period).await?;
        let stops = store::registers::stops(&*transaction, now).await?;
        let mut registers = Registers {
            version,
            keys,
            quiet,
            releases: proven.releases_now(&stops, now)?,
            staff: proven.staff.clone(),
            stops,
            mandate: None,
            rule: None,
            destination: None,
            labels: BTreeMap::new(),
            debits: None,
            policy,
        };
        self.keys_proven(&*transaction, &proven, &registers, (&named, payer))
            .await?;
        for evidence in &request.evidence {
            if let Evidence::Mandate { id, .. } = evidence {
                registers.mandate = self.mandate_of(&*transaction, &proven, id).await?;
            }
        }
        registers.destination = proven
            .destination(order.to_hash, order.exit)
            .map(|held| held.entry.clone());
        transaction.commit().await?;
        Ok(registers)
    }

    /// The keys that the evidence names, and the quiet periods of their persons and the payer.
    async fn keys_proven<D: GenericClient>(
        &self,
        client: &D,
        proven: &Proven,
        registers: &Registers,
        (named, payer): (&[String], Option<String>),
    ) -> Result<(), GuardError> {
        let mut parties: BTreeSet<String> = payer.into_iter().collect();
        for thumb in named {
            let (row, entered) = (registers.keys.get(thumb), proven.keys.get(thumb));
            let alarm = || unproven("approval_key", thumb);
            let (row, entered) = match (row, entered) {
                (None, None) => continue,
                (Some(row), Some(entered)) => (row, entered),
                _ => return Err(alarm()),
            };
            parties.insert(entered.party.clone());
            let key = self.key_proof(client, proven, (thumb, entered)).await?;
            let held = proven
                .held
                .iter()
                .any(|(since, n)| entered.at > *since && entered.n < *n);
            let kind = match row.kind {
                KeyKind::Approval => "approval",
                KeyKind::Phone => "phone",
            };
            let waits = held || row.waiting && waited(proven, entered);
            let same = row.party.write() == entered.party
                && kind == key.kind
                && row.key == PersonKey::new(&key.public).map_err(|_| alarm())?
                && row.added_at == entered.at
                && row.ended == proven.ended.contains(thumb)
                && row.waiting == waits;
            if !same {
                return Err(alarm());
            }
        }
        for party in parties {
            let since = proven
                .added_keys
                .get(&party)
                .max(proven.reported.get(&party));
            let until = since.map(|since| after(*since, registers.policy.content.quiet_period));
            if registers.quiet.get(&party).copied() != until {
                return Err(unproven("quiet", &party));
            }
        }
        Ok(())
    }

    /// Reads the enrolment of one key and checks all of it again.
    pub(super) async fn key_proof<D: GenericClient>(
        &self,
        client: &D,
        proven: &Proven,
        (thumb, entered): (&str, &Entered),
    ) -> Result<Verified, GuardError> {
        let alarm = || unproven("approval_key", thumb);
        #[cfg(test)]
        if let Some((kind, public)) = proven.fixtures.get(thumb) {
            let (kind, public) = (*kind, public.clone());
            return Ok(Verified { kind, public });
        }
        let query = "SELECT proof FROM guard.journal WHERE n = $1";
        let row = maybe(client, query, &[&store::signed(entered.n)?]).await?;
        let proof: Vec<u8> = row.ok_or_else(alarm)?.try_get(0)?;
        if Hash::of(&proof) != entered.proof {
            return Err(alarm());
        }
        let releases = proven.all_releases()?;
        self.verified(&proof, thumb, &releases).ok_or_else(alarm)
    }
}

/// A key that came when its hour was full waits from the first: the entry that says so for the
/// others of its hour comes before its own.
fn waited(proven: &Proven, entered: &Entered) -> bool {
    proven
        .held
        .iter()
        .any(|(since, n)| entered.at > *since && entered.n > *n)
}

impl Proven {
    /// Every release that was ever approved, to check what was confirmed earlier.
    pub(super) fn all_releases(&self) -> Result<Releases, Fault> {
        self.releases_where(|_, _| true)
    }

    /// The approved releases that have not ended and that no order of the watch holds back.
    pub(super) fn releases_now(&self, stops: &Stops, now: Instant) -> Result<Releases, Fault> {
        self.releases_where(|digest, ended| {
            !ended && !stops.stopped(&Scope::Release(digest.clone()), now)
        })
    }

    fn releases_where(&self, counts: impl Fn(&Text, bool) -> bool) -> Result<Releases, Fault> {
        let releases = self
            .releases
            .iter()
            .filter_map(|(digest, (languages, ended))| {
                let Ok(digest) = Text::read(digest) else {
                    return Some(Err(Fault));
                };
                if !counts(&digest, *ended) {
                    return None;
                }
                let languages = languages.iter().map(|one| Language::read(one));
                let languages = languages.collect::<Result<_, _>>().map_err(|_| Fault);
                Some(languages.map(|languages| Release { digest, languages }))
            });
        let releases = releases.collect::<Result<Vec<_>, Fault>>()?;
        Releases::new(releases).map_err(|_| Fault)
    }

    /// The latest version that acts: nobody has objected to it, and it only tightens or its
    /// waiting is over.
    pub(super) fn acting(&self, now: Instant) -> Option<(u32, &Version)> {
        let mut latest = self.policies.iter().rev();
        let acting =
            latest.find(|(_, one)| !one.objected && (!one.loosens || one.effective <= now))?;
        Some((*acting.0, acting.1))
    }

    /// The policy that acts; without one nothing is decided.
    pub(super) fn policy(&self, now: Instant) -> Result<Policy, Fault> {
        let (version, held) = self.acting(now).ok_or(Fault)?;
        Ok(Policy {
            version,
            content: PolicyContent::read(&held.content).ok_or(Fault)?,
            digest: Hash::of(held.content.as_bytes()),
            effective_at: Some(held.effective),
        })
    }

    /// The destination that has not ended for this account and exit.
    pub(super) fn destination(&self, to: proofs::Hash, exit: proofs::Exit) -> Option<&Held> {
        self.destinations.iter().rev().find_map(|(id, held)| {
            let acts = !self.ended_destinations.contains(id);
            let fits = held.entry.to_hash == to && held.exit == exit;
            (acts && fits).then_some(held)
        })
    }

    /// Whether what a stored decision may have relied on has ended since.
    pub(super) fn withdrawn(&self, request: &PermitRequest, order: &Order) -> bool {
        let mandate = request.evidence.iter().any(|evidence| match evidence {
            Evidence::Mandate { id, .. } => self.ended_mandates.contains(&id.write()),
            _ => false,
        });
        let registered = self
            .destinations
            .values()
            .any(|held| held.entry.to_hash == order.to_hash);
        mandate || registered && self.destination(order.to_hash, order.exit).is_none()
    }
}
