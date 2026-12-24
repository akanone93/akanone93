// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The proofs of a set. The service checks each one itself, over the exact content of the case;
//! what the caller says about them decides nothing.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use proofs::{
    ApprovalId, Hash, Instant, PartyId, PersonKey, PersonWay, Seen, Shown, StaffId, StaffKind,
    Word as _,
};

use crate::request::{GivenProof, PhoneEvidence};
use crate::rules::sets::{Case, ProofKind, Verdict};
use crate::rules::weak::rest;
use crate::service::PinService;
use crate::settings::Settings;
use crate::staff::{self, StaffEvidence};
use crate::store::phone::{self, KnownPhone};
use crate::store::recovery::{self, Recovery};
use crate::store::{Tx, lists};
use crate::{Guard, KeyService, PinError, Source};

/// The right to confirm a person who is present, and the operation that uses it.
const CONFIRM: (&str, &str) = ("identity.ConfirmPerson", "wallet.identity.confirm_person");
/// The right to decide a recovery, and the operation that uses it.
const REVIEW: (&str, &str) = ("identity.DecideRecovery", "wallet.identity.review");
/// A statement about a person counts for so long after the check.
const RECENT: u64 = 15 * 60_000;
/// The most proofs of one call.
const MOST: usize = 10;

/// What the proofs must be about.
pub(super) struct Matter<'a> {
    pub(super) case: Case,
    pub(super) party: &'a PartyId,
    /// The exact bytes that every proof confirms.
    pub(super) content: &'a [u8],
    /// The phone from which the envelope came.
    pub(super) phone_key: Option<Hash>,
    pub(super) phones: &'a [KnownPhone],
    pub(super) approval: Option<&'a ApprovalId>,
    pub(super) settings: &'a Settings,
    pub(super) now: Instant,
}

/// A complete set.
#[derive(Default)]
pub(super) struct Enough {
    /// The proofs by what makes each one unique; they are used up with the call.
    pub(super) used: Vec<Hash>,
    /// The recovery whose waiting time was part of it.
    pub(super) waited: Option<ApprovalId>,
    pub(super) guardian: bool,
}

/// What was found so far.
#[derive(Default)]
struct Found {
    kinds: Vec<ProofKind>,
    used: Vec<Hash>,
    signers: Vec<StaffId>,
    waits: bool,
    wait_until: Option<Instant>,
    guardian: bool,
}

impl Found {
    fn add(&mut self, kind: ProofKind, used: Hash) {
        self.kinds.push(kind);
        self.used.push(used);
    }
}

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Checks every proof and that they are a complete set. One that does not hold refuses the
    /// call, even if the others would be enough.
    ///
    /// # Errors
    /// [`PinError::ProofInvalid`], or [`PinError::RecoveryWaiting`] if only the time is missing.
    pub(super) async fn check_set(
        &self,
        tx: &Tx<'_>,
        matter: &Matter<'_>,
        given: &[GivenProof],
    ) -> Result<Enough, PinError> {
        if given.len() > MOST {
            return Err(PinError::ProofInvalid);
        }
        let mut found = Found::default();
        for proof in given {
            self.check_one(tx, matter, proof, &mut found).await?;
        }
        if phone::is_used(tx, &found.used).await? {
            return Err(PinError::ProofInvalid);
        }
        match matter.case.verdict(&found.kinds, found.wait_until) {
            Verdict::Full => Ok(Enough {
                used: found.used,
                waited: matter.approval.filter(|_| found.waits).cloned(),
                guardian: found.guardian,
            }),
            Verdict::Waiting(until) => Err(PinError::RecoveryWaiting {
                after: rest(until, matter.now),
            }),
            Verdict::Missing => Err(PinError::ProofInvalid),
        }
    }

    async fn check_one(
        &self,
        tx: &Tx<'_>,
        matter: &Matter<'_>,
        proof: &GivenProof,
        found: &mut Found,
    ) -> Result<(), PinError> {
        match proof {
            GivenProof::OwnPhone(evidence) => {
                let own = matter.phones.iter();
                let mut own = own.filter(|phone| Some(phone.phone_key) == matter.phone_key);
                let phone = own.next().ok_or(PinError::ProofInvalid)?;
                let used = self.signature_of(phone, matter, evidence)?;
                found.add(ProofKind::OwnPhone, used);
            }
            GivenProof::OldPhone(evidence) => {
                let phones = matter.phones.iter();
                let others = phones.filter(|phone| Some(phone.phone_key) != matter.phone_key);
                let used = self.signature_of_trusted(others, matter, evidence)?;
                found.add(ProofKind::OldPhone, used);
            }
            GivenProof::Guardian(evidence) => {
                let expected = phone::expected(tx, matter.party).await?;
                let guardian = expected.and_then(|expected| expected.guardian);
                let guardian = guardian.ok_or(PinError::ProofInvalid)?;
                let phones = phone::known(tx, &guardian).await?;
                let used = self.signature_of_trusted(phones.iter(), matter, evidence)?;
                found.used.push(used);
                found.guardian = true;
            }
            GivenProof::Branch(signatures) => {
                self.check_staff(tx, matter, signatures, CONFIRM, found)
                    .await?;
                found.kinds.push(ProofKind::Branch);
            }
            GivenProof::Review(signatures) => {
                self.check_staff(tx, matter, signatures, REVIEW, found)
                    .await?;
            }
            // The declared content that a confirmer signs names no person, so its signature
            // says nothing about this one.
            GivenProof::Agent(_) => return Err(PinError::ProofInvalid),
            GivenProof::Linked(statement) => {
                let used = self
                    .check_person(tx, matter, statement, PersonWay::SignIn)
                    .await?;
                found.add(ProofKind::Linked, used);
            }
            GivenProof::Face(statement) => {
                let used = self
                    .check_person(tx, matter, statement, PersonWay::Face)
                    .await?;
                found.add(ProofKind::Face, used);
            }
            GivenProof::Number => found.kinds.push(ProofKind::Number),
            GivenProof::Wait => self.check_wait(tx, matter, found).await?,
        }
        Ok(())
    }

    /// A phone that is still in its own cooling-off speaks for no other one. The first phone of
    /// a person has none.
    fn signature_of_trusted<'a>(
        &self,
        phones: impl Iterator<Item = &'a KnownPhone>,
        matter: &Matter<'_>,
        evidence: &PhoneEvidence,
    ) -> Result<Hash, PinError> {
        let cooling_off = matter.settings.cooling_off();
        let mut trusted = phones.filter(|phone| {
            let age = matter.now.since(phone.since);
            phone.first || age.is_some_and(|age| age >= cooling_off)
        });
        let key = PersonKey::new(&evidence.public).map_err(|_| PinError::ProofInvalid)?;
        let phone = trusted
            .find(|phone| phone.signer() == key.thumbprint())
            .ok_or(PinError::ProofInvalid)?;
        self.signature_of(phone, matter, evidence)
    }

    /// The signature with which this phone confirms, over the content of the case.
    fn signature_of(
        &self,
        phone: &KnownPhone,
        matter: &Matter<'_>,
        evidence: &PhoneEvidence,
    ) -> Result<Hash, PinError> {
        let key = PersonKey::new(&evidence.public).map_err(|_| PinError::ProofInvalid)?;
        if key.thumbprint() != phone.signer() || Shown::read(&evidence.shown).is_err() {
            return Err(PinError::ProofInvalid);
        }
        let signed = self.signed(matter.content, &evidence.shown);
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, evidence.public)
            .verify(signed.as_bytes(), &evidence.signature)
            .map_err(|_| PinError::ProofInvalid)?;
        // The content and not what was shown: one confirmation counts once in every language.
        let key = phone.signer();
        Ok(once(b"phone", &[key.as_bytes(), matter.content]))
    }

    /// At least two different members of staff with the right have signed the content of this
    /// case for this person. Nobody signs in two roles.
    async fn check_staff(
        &self,
        tx: &Tx<'_>,
        matter: &Matter<'_>,
        signatures: &[StaffEvidence],
        (op, right): (&str, &str),
        found: &mut Found,
    ) -> Result<(), PinError> {
        let person = matter.party.write();
        let order = staff::Order {
            kind: StaffKind::Access,
            op: Some(op),
            object: &person,
            complete: matter.content,
        };
        let signers = staff::check(tx, signatures, &order, &self.setup.places, matter.now).await?;
        if signers.len() < 2 || !signers.iter().all(|signer| signer.has(right)) {
            return Err(PinError::ProofInvalid);
        }
        for signer in signers {
            if found.signers.contains(&signer.key.staff) {
                return Err(PinError::ProofInvalid);
            }
            found.signers.push(signer.key.staff);
        }
        let first = signatures.first().ok_or(PinError::ProofInvalid)?;
        found.used.push(once(b"staff", &[&first.content]));
        Ok(())
    }

    /// The statement of a connector program that it has recognised this person, for exactly
    /// this content and not long ago.
    async fn check_person(
        &self,
        tx: &Tx<'_>,
        matter: &Matter<'_>,
        statement: &str,
        way: PersonWay,
    ) -> Result<Hash, PinError> {
        let known = lists::connector_keys(tx, matter.now).await?;
        let statement = self
            .connector_statement(statement, &known, matter.now)
            .map_err(|_| PinError::ProofInvalid)?;
        let common = statement.common();
        let used = once(
            b"statement",
            &[
                common.iss.as_str().as_bytes(),
                common.jti.as_str().as_bytes(),
            ],
        );
        // The register is `used_proof`: it is asked for all proofs of the call together, and
        // written in the transaction in which they count.
        // The register of used statements is `pin.used_proof`, asked before anything is
        // stored.
        let usage = statement.entry().entered();
        let statement = statement
            .use_once(usage)
            .map_err(|_| PinError::ProofInvalid)?;
        let Seen::Person(seen) = &statement.body().seen else {
            return Err(PinError::ProofInvalid);
        };
        let recent = match matter.now.since(seen.network_time) {
            Some(age) => age <= RECENT,
            None => seen.network_time <= statement.common().iat,
        };
        let fits = seen.subject == *matter.party
            && seen.content == Some(Hash::of(matter.content))
            && seen.way == way
            && recent;
        if fits {
            Ok(used)
        } else {
            Err(PinError::ProofInvalid)
        }
    }

    /// The waiting time counts on the own clock, for a recovery of this person that was neither
    /// stopped nor used.
    async fn check_wait(
        &self,
        tx: &Tx<'_>,
        matter: &Matter<'_>,
        found: &mut Found,
    ) -> Result<(), PinError> {
        let id = matter.approval.ok_or(PinError::ProofInvalid)?;
        let Recovery::Open(open) = recovery::find(tx, id).await? else {
            return Err(PinError::ProofInvalid);
        };
        if open.party != *matter.party || open.expires_at <= matter.now {
            return Err(PinError::ProofInvalid);
        }
        found.waits = true;
        if open.wait_until <= matter.now {
            found.kinds.push(ProofKind::Wait);
        } else {
            found.wait_until = Some(open.wait_until);
        }
        Ok(())
    }
}

/// What makes a proof the same proof, also with another signature under it.
fn once(kind: &[u8], parts: &[&[u8]]) -> Hash {
    let hashes = parts.iter().map(|part| *Hash::of(part).as_bytes());
    let hashes: Vec<[u8; 32]> = hashes.collect();
    Hash::of(&[Hash::of(kind).as_bytes().as_slice(), &hashes.concat()].concat())
}
