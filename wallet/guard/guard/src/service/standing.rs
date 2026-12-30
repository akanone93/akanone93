// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Mandates and registered destinations: what allows money to move without a confirmation for
//! each payment. Each enters only with evidence that the guard checks itself and ends at once.
//! They are kept in the chain of the registers alone.

use proofs::{
    Date, Destination, Effect, Enrolled, Exit, Hash, Instant, Label, Mandate as Confirmed,
    MandateId, Money, Name, PartyId, Payee, Reference, Rhythm, Schedule, StaffKind, Text,
    Word as _,
};

use super::proven::{Proven, unproven};
use super::{Clock, Guard, Operation, Signer};
use crate::canonical::Sheet;
use crate::decision::facts::{Mandate, Registered};
use crate::home::{Desk, UsedStatement};
use crate::people::{self, KnownKeys, Register};
use crate::refusal::GuardError;
use crate::request::{Confirmation, ConfirmationMethod, StaffSignature};
use crate::staff::StaffList;
use crate::store::journal::{self, Field, record};
use crate::store::{self, Fault, maybe};
use crate::store::{alarms, record};
use crate::time::after;

const REFUSED: GuardError = GuardError::EvidenceInvalid;
const PERMISSION: &str = "wallet.guard.destination";
/// How a proof with clear values begins in the chain; the database takes no other.
const SEALED: &[u8] = b"sealed1:";

/// Overwrites clear values before their memory is given back.
pub(super) fn wipe(clear: &mut [u8]) {
    clear.fill(0);
    core::hint::black_box(clear);
}

/// A mandate with the confirmation of the person whose money it moves.
#[derive(Clone)]
pub struct MandateGrant {
    /// Its ID.
    pub id: MandateId,
    /// Whose money it moves.
    pub party: PartyId,
    /// Where the money goes.
    pub to: Destination,
    /// The label of the destination, where it has one.
    pub label: Option<Label>,
    /// Whose name stands there.
    pub name: Name,
    /// The largest amount of one execution.
    pub most: Money,
    /// Rhythm, number of executions and last day.
    pub schedule: Schedule,
    /// The confirmation.
    pub confirmation: Confirmation,
}

/// A destination of payments that need no confirmation of their own, with the signatures of two
/// staff.
#[derive(Clone)]
pub struct DestinationGrant {
    /// Its ID; a changed destination is a new one.
    pub id: Text,
    /// Whose account it is.
    pub owner: proofs::Owner,
    /// The machine form of the account.
    pub to: Destination,
    /// The exit that it may be used with.
    pub exit: Exit,
    /// Its own cap for a day.
    pub cap_day: Money,
    /// The one who prepared and the one who approved.
    pub signatures: Vec<StaffSignature>,
}

impl DestinationGrant {
    /// The complete content whose hash the staff sign.
    ///
    /// # Errors
    /// The refusal of the canonical form.
    pub fn complete(&self) -> Result<String, proofs::Refusal> {
        Sheet::default()
            .text("id", self.id.as_str())
            .text("owner", self.owner.write())
            .text("to", self.to.write())
            .text("exit", self.exit.write())
            .text("cap_day", self.cap_day.minor_units().to_string())
            .text("currency", self.cap_day.currency().write())
            .write()
    }
}

impl<S: Signer, C: Clock> Guard<S, C> {
    async fn sealed_proof(&self, proof: &impl Field) -> Result<Vec<u8>, GuardError> {
        let mut clear = journal::pack(proof);
        let sealed = self.signer.seal(&clear).await;
        wipe(&mut clear);
        Ok([SEALED, &sealed.ok_or(GuardError::GuardUnavailable)?].concat())
    }

    /// The clear proof of a sealed one; nothing where the entry has not this form.
    pub(super) async fn unsealed(&self, stored: &[u8]) -> Result<Option<Vec<u8>>, GuardError> {
        let sealed = journal::unpack::<Vec<u8>>(stored).ok();
        let Some(sealed) = sealed.as_deref().and_then(|one| one.strip_prefix(SEALED)) else {
            return Ok(None);
        };
        let clear = self.signer.open(sealed).await;
        clear.map(Some).ok_or(GuardError::GuardUnavailable)
    }

    /// Enters a mandate that the person has confirmed. A mandate of a company needs the rule of
    /// the company, which no evidence can enter yet: it is refused.
    ///
    /// # Errors
    /// `EVIDENCE_INVALID`; `GUARD_UNAVAILABLE`.
    pub async fn register_mandate(
        &self,
        caller: &str,
        grant: &MandateGrant,
    ) -> Result<(), GuardError> {
        self.serve(caller, async move {
            self.may(Operation::RegisterMandate, caller)?;
            let mut client = self.pool.get().await?;
            let (transaction, now) = self.adding(caller, &mut client).await?;
            let mut proven = self.proven.lock().await;
            let id = grant.id.write();
            if let Some(held) = proven.mandates.get(&id) {
                let query = "SELECT proof FROM guard.journal WHERE n = $1";
                let row = maybe(&*transaction, query, &[&store::signed(held.n)?]).await?;
                let stored: Vec<u8> = row.ok_or(Fault)?.try_get(0)?;
                let mut clear = self.unsealed(&stored).await?.ok_or(Fault)?;
                let held = journal::unpack::<(Instant, MandateGrant)>(&clear);
                wipe(&mut clear);
                let (_, held) = held?;
                let same = held.confirmation.content == grant.confirmation.content;
                return if same { Ok(()) } else { Err(REFUSED) };
            }
            let policy = proven.policy(now)?;
            let since = proven.added_keys.get(&grant.party.write());
            let since = since.max(proven.reported.get(&grant.party.write()));
            // Nothing that moves money later is entered while the person is quiet.
            if since.is_some_and(|one| now < after(*one, policy.content.quiet_period)) {
                return Err(GuardError::CapReached {
                    again: since.map(|one| after(*one, policy.content.quiet_period)),
                });
            }
            let (_, used) = self
                .confirmed(&*transaction, &proven, grant, (now, u64::MAX))
                .await?;
            let key = grant.confirmation.key.map(|key| key.write());
            if key.is_none_or(|key| proven.ended.contains(&key)) {
                return Err(REFUSED);
            }
            if !record::spend(&*transaction, &used, &format!("mandate {id}")).await? {
                return Err(REFUSED);
            }
            let name = format!("{id} {}", grant.party.write());
            let proof = self.sealed_proof(&(now, grant.clone())).await?;
            journal::note(&*transaction, "mandate", &name, &proof).await?;
            self.seal(&*transaction, true).await?;
            transaction.commit().await?;
            // The next look reads the entry from the chain.
            proven.sealed = proven.sealed.max(proven.n);
            Ok(())
        })
        .await
    }

    /// Ends a mandate at once, also one that has not arrived yet.
    ///
    /// # Errors
    /// `EVIDENCE_INVALID` for a wrong caller; `GUARD_UNAVAILABLE`.
    pub async fn end_mandate(&self, caller: &str, id: &MandateId) -> Result<(), GuardError> {
        self.serve(caller, async move {
            self.may(Operation::EndMandate, caller)?;
            self.ended("mandate_end", &id.write()).await
        })
        .await
    }

    /// Enters a destination with the signatures of two staff. It is used only after
    /// `guard.destinationWait`. The confirmation of an owner has no form yet and is refused.
    ///
    /// # Errors
    /// `EVIDENCE_INVALID`; `GUARD_UNAVAILABLE`.
    pub async fn register_destination(
        &self,
        caller: &str,
        grant: &DestinationGrant,
    ) -> Result<(), GuardError> {
        self.serve(caller, async move {
            self.may(Operation::RegisterDestination, caller)?;
            let mut client = self.pool.get().await?;
            let (transaction, now) = self.adding(caller, &mut client).await?;
            let proven = self.proven.lock().await;
            let id = grant.id.as_str();
            if let Some(held) = proven.destinations.get(id) {
                let same = held.entry.to_hash == Hash::of(grant.to.write().as_bytes())
                    && held.entry.owner == grant.owner;
                return if same { Ok(()) } else { Err(REFUSED) };
            }
            let wait = proven.policy(now)?.content.destination_wait;
            self.granted(&proven.staff, grant, now)?;
            let proof = self.sealed_proof(&(now, wait, grant.clone())).await?;
            let told = (Some(grant.owner.write()), Some(grant.exit.write()));
            let account = Some(self.shown_as(&grant.to).await?);
            alarms::tell(&*transaction, id, told, account, ("registered", now)).await?;
            self.entered(transaction, ("destination", id), &proof, true)
                .await
        })
        .await
    }

    /// Ends a destination at once, also while it waits. The request of the part that owns it is
    /// enough.
    ///
    /// # Errors
    /// `EVIDENCE_INVALID` for a wrong caller; `GUARD_UNAVAILABLE`.
    pub async fn end_destination(&self, caller: &str, id: &Text) -> Result<(), GuardError> {
        self.serve(caller, async move {
            self.may(Operation::EndDestination, caller)?;
            self.ended("destination_end", id.as_str()).await
        })
        .await
    }

    async fn ended(&self, register: &str, id: &str) -> Result<(), GuardError> {
        let mut client = self.pool.get().await?;
        let (transaction, now) = self.taking(&mut client).await?;
        if register == "destination_end" {
            alarms::tell(&*transaction, id, (None, None), None, ("ended", now)).await?;
        }
        let none = Vec::<u8>::new();
        self.entered(transaction, (register, id), &none, false)
            .await
    }

    /// Of a payout account the keyed hash and the last four characters.
    async fn shown_as(&self, to: &Destination) -> Result<(Hash, String), GuardError> {
        let mut written = to.write().into_bytes();
        let keyed = self.signer.keyed(Hash::of(&written).as_bytes()).await;
        let last = written.len().saturating_sub(4);
        let tail = String::from_utf8_lossy(written.get(last..).unwrap_or_default()).into_owned();
        wipe(&mut written);
        Ok((keyed.ok_or(GuardError::GuardUnavailable)?, tail))
    }

    /// Two staff with the right for destinations have signed exactly this one.
    fn granted(
        &self,
        list: &StaffList,
        grant: &DestinationGrant,
        now: Instant,
    ) -> Result<(), GuardError> {
        let when = self.home.when(now);
        let complete = grant.complete().map_err(|_| REFUSED)?;
        let two = list
            .check_two(&grant.signatures, (&[PERMISSION], PERMISSION), when)
            .ok_or(REFUSED)?;
        let fits = two.are_for(StaffKind::Config, grant.id.as_str(), &complete)
            && two.content.op.as_str() == "guard.RegisterDestination"
            && two.content.effect == Effect::Loosens;
        if fits { Ok(()) } else { Err(REFUSED) }
    }

    /// A destination of the chain again, as it was checked when it came.
    pub(super) fn destination_entry(
        &self,
        staff: &StaffList,
        (now, wait, grant): (Instant, u64, DestinationGrant),
    ) -> Result<Held, GuardError> {
        self.granted(staff, &grant, now)?;
        Ok(Held {
            entry: Registered {
                id: grant.id.as_str().to_owned(),
                to_hash: Hash::of(grant.to.write().as_bytes()),
                owner: grant.owner.clone(),
                usable_from: after(now, wait),
                cap_day: grant.cap_day.clone(),
            },
            exit: grant.exit,
        })
    }

    /// The confirmation of a mandate, checked with a key that the register held for the person
    /// before the entry `before`.
    async fn confirmed<D: tokio_postgres::GenericClient>(
        &self,
        client: &D,
        proven: &Proven,
        grant: &MandateGrant,
        (now, before): (Instant, u64),
    ) -> Result<(Hash, Vec<UsedStatement>), GuardError> {
        let thumb = grant.confirmation.key.ok_or(REFUSED)?.write();
        let entered = proven.keys.get(&thumb).ok_or(REFUSED)?;
        if entered.n >= before || entered.party != grant.party.write() {
            return Err(REFUSED);
        }
        let key = self.key_proof(client, proven, (&thumb, entered)).await?;
        let public = Some(proofs::PersonKey::new(&key.public).map_err(|_| REFUSED)?);
        let by_pin = grant.confirmation.method == ConfirmationMethod::Pin;
        if by_pin != (key.kind == "phone") {
            return Err(REFUSED);
        }
        let person = Enrolled {
            person: grant.party.clone(),
            phone_key: by_pin.then(|| public.clone()).flatten(),
            approval_key: (!by_pin).then_some(public).flatten(),
        };
        let releases = proven.all_releases()?;
        let register = Register {
            keys: &KnownKeys::new(),
            releases: &releases,
        };
        let mut desk = Desk::new(&self.home, now);
        let facts = Confirmed {
            payee: Payee::new(grant.to.clone(), grant.label.clone()).map_err(|_| REFUSED)?,
            name: grant.name.clone(),
            most: grant.most.clone(),
            schedule: grant.schedule,
        };
        let (given, _) = people::check(&mut desk, register, &grant.confirmation, &person, facts)?;
        if given.reference != Reference::Mandate(grant.id.clone()) {
            return Err(REFUSED);
        }
        Ok((given.hash, desk.used))
    }

    /// The mandate that a request names, read from the chain and checked again.
    pub(super) async fn mandate_of<D: tokio_postgres::GenericClient>(
        &self,
        client: &D,
        proven: &Proven,
        id: &MandateId,
    ) -> Result<Option<Mandate>, GuardError> {
        let name = id.write();
        let Some(held) = proven.mandates.get(&name) else {
            return Ok(None);
        };
        let alarm = || unproven("mandate", &name);
        let query = "SELECT proof FROM guard.journal WHERE n = $1";
        let row = maybe(client, query, &[&store::signed(held.n)?]).await?;
        let proof: Vec<u8> = row.ok_or_else(alarm)?.try_get(0)?;
        if Hash::of(&proof) != held.proof {
            return Err(alarm());
        }
        let mut clear = self.unsealed(&proof).await?.ok_or_else(alarm)?;
        let read = journal::unpack::<(Instant, MandateGrant)>(&clear);
        wipe(&mut clear);
        let (now, grant) = read.map_err(|_| alarm())?;
        if grant.id != *id || grant.party.write() != held.party {
            return Err(alarm());
        }
        let checked = self.confirmed(client, proven, &grant, (now, held.n)).await;
        let (evidence, _) = checked.map_err(|_| alarm())?;
        let (rhythm, number, ends_on) = schedule_of(grant.schedule)?;
        Ok(Some(Mandate {
            id: grant.id,
            party: grant.party,
            to_hash: Hash::of(grant.to.write().as_bytes()),
            most: grant.most,
            rhythm,
            times: number,
            ends_on,
            evidence,
            ended: proven.ended_mandates.contains(&name),
        }))
    }
}

/// A destination as the chain holds it.
pub(super) struct Held {
    pub(super) entry: Registered,
    pub(super) exit: Exit,
}

/// The three parts of a schedule, from the form in which it writes itself.
fn schedule_of(schedule: Schedule) -> Result<(Rhythm, Option<u32>, Option<Date>), Fault> {
    let written = schedule.write();
    let mut parts = written.splitn(3, ';');
    let rhythm = Rhythm::read(parts.next().ok_or(Fault)?).map_err(|_| Fault)?;
    let times = parts.next().filter(|one| *one != "-").map(str::parse);
    let last = parts.next().filter(|one| *one != "-").map(Date::read);
    Ok((
        rhythm,
        times.transpose().map_err(|_| Fault)?,
        last.transpose().map_err(|_| Fault)?,
    ))
}

record!(MandateGrant {
    id,
    party,
    to,
    label,
    name,
    most,
    schedule,
    confirmation
});
record!(DestinationGrant {
    id,
    owner,
    to,
    exit,
    cap_day,
    signatures
});

#[cfg(test)]
#[path = "../tests/destination_at.rs"]
mod destination_at;
