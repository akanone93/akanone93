// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Look-ups over keyed hashes, the erasure and the re-wrapping of keys. Every party that a
//! look-up shows is recorded with the purpose (PTY-011 to PTY-017).

use std::collections::BTreeMap;

use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::keys::KeyKind;
use crate::module::{party_of, row};
use crate::queries::{
    Erase, FindContact, FindNumber, LegalHold, LogReading, Names, OrganisationNames, Rewrap,
    RewrapBatch, Search,
};
use crate::register::clear;
use crate::seal::unseal;
use crate::{
    Fault, FindByValueRequest, Parties, PartyErased, PartyError, PartyEvent, PartyKind, PartyMatch,
    PartyState, PartyValueKind, SearchByNameRequest,
};

/// A party that a look-up found: ID, kind, state and wrapped contact key.
type Found = (RowId, String, String, Option<Vec<u8>>);

/// Who reads, and why.
#[derive(Clone, Copy)]
pub(crate) struct Reading<'a> {
    pub(crate) operation: &'static str,
    pub(crate) principal: &'a str,
    pub(crate) purpose: Option<&'a str>,
    pub(crate) reason: &'a str,
}

/// The first two letters and a mark: enough to recognise, not to know.
fn mask(part: &str) -> String {
    let shown: String = part
        .chars()
        .take(if part.chars().count() > 2 { 2 } else { 1 })
        .collect();
    format!("{shown}•")
}

const fn general(fault: kit_errors::GeneralError) -> Fault {
    Fault::General(fault)
}

impl Parties {
    /// Parties that have a value.
    ///
    /// # Errors
    /// `WLT-1301` for a value outside its format.
    pub(crate) async fn find(
        &self,
        ctx: &mut Context,
        reading: Reading<'_>,
        request: &FindByValueRequest,
    ) -> Result<Vec<PartyMatch>, Fault> {
        let value = clear(&request.value);
        let limit = i64::from(self.settings.search_max_results);
        let (kind, compared) = match request.kind {
            PartyValueKind::Phone => ("phone", crate::normal::phone(value)?.to_owned()),
            PartyValueKind::Email => ("email", crate::normal::email(value)?),
            PartyValueKind::IdentityNumber => ("identity_number", crate::normal::number(value)?),
            PartyValueKind::DocumentNumber | PartyValueKind::BankAccount => {
                return Err(general(kit_errors::GeneralError::FeatureDisabled));
            }
        };
        let register = request.register.as_ref().map(kit_contract::Code::as_str);
        let compared = &compared;
        let boundary = Boundary::new("party.Find", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("party.FindByValue"), |tx| {
            Box::pin(async move {
                let found = if request.kind == PartyValueKind::IdentityNumber {
                    let register = register.ok_or(Fault::field("register"))?;
                    let hash = self.sealer.hash(&[kind, register, compared]);
                    tx.all::<FindNumber>((register, &hash, limit)).await?
                } else {
                    let hash = self.sealer.hash(&[kind, compared]);
                    tx.all::<FindContact>((&hash, kind, limit)).await?
                };
                self.shown(tx, reading, found).await
            })
        })
        .await
    }

    /// Parties with exact name parts and a date of birth (PTY-012).
    ///
    /// # Errors
    /// `WLT-1304` for a partial name, a wildcard or no date of birth.
    pub(crate) async fn search(
        &self,
        ctx: &mut Context,
        reading: Reading<'_>,
        request: &SearchByNameRequest,
    ) -> Result<Vec<PartyMatch>, Fault> {
        let broad = Fault::Refused(PartyError::SearchTooBroad);
        let Some(birth) = request.date_of_birth.as_ref().map(clear) else {
            return Err(broad);
        };
        let texts: Vec<&str> = request.name_parts.iter().map(clear).collect();
        if texts.iter().any(|t| crate::normal::is_partial(t)) || texts.len() > 10 {
            return Err(broad);
        }
        let mut hashes: Vec<Vec<u8>> = texts
            .iter()
            .flat_map(|t| crate::normal::name_parts(t))
            .map(|part| self.sealer.hash(&["name", &part]))
            .collect();
        hashes.sort();
        hashes.dedup();
        if hashes.is_empty() {
            return Err(broad);
        }
        let birth = kit_ids::CalendarDate::parse(birth).map_err(|_| broad)?;
        let birth = self.sealer.hash(&["birth", &birth.to_string()]);
        let count = i64::try_from(hashes.len()).map_err(|_| Fault::Damaged("count"))?;
        let limit = i64::from(self.settings.search_max_results.min(100));
        let (birth, hashes) = (&birth, &hashes);
        let boundary = Boundary::new("party.Search", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("party.SearchByName"), |tx| {
            Box::pin(async move {
                let found = tx.all::<Search>((birth, hashes, count, limit)).await?;
                self.shown(tx, reading, found).await
            })
        })
        .await
    }

    /// Masks the names of what was found and records the reading.
    async fn shown(
        &self,
        tx: &mut Tx<'_>,
        reading: Reading<'_>,
        found: Vec<Found>,
    ) -> Result<Vec<PartyMatch>, Fault> {
        let ids: Vec<RowId> = found.iter().map(|f| f.0).collect();
        let fields = ["name_display".to_owned()];
        let params = (
            &*ids,
            reading.operation,
            reading.principal,
            reading.purpose,
            reading.reason,
            &fields[..],
        );
        tx.optional::<LogReading>(params).await?;
        let mut persons = BTreeMap::new();
        for (id, _, given, family) in tx.all::<Names>((&ids,)).await? {
            persons.entry(id).or_insert((given, family));
        }
        let organisations: BTreeMap<RowId, Vec<u8>> = tx
            .all::<OrganisationNames>((&ids,))
            .await?
            .into_iter()
            .collect();
        let mut all = Vec::new();
        for (id, kind, state, wrapped) in found {
            let party = party_of(id)?;
            let wrapped = wrapped.ok_or(Fault::Damaged("key"))?;
            let key = self.sealer.open(party, KeyKind::Contact, &wrapped).await?;
            let mut names = Vec::new();
            if let Some((given, family)) = persons.get(&id) {
                for (place, sealed) in [("name.given", given), ("name.family", family)] {
                    if let Some(sealed) = sealed {
                        names.push(mask(&unseal(&key, party, place, sealed)?));
                    }
                }
            } else if let Some(sealed) = organisations.get(&id) {
                names.push(mask(&unseal(
                    &key,
                    party,
                    "organisation.legal_name",
                    sealed,
                )?));
            }
            all.push(PartyMatch {
                party_id: party,
                kind: PartyKind::of(&kind).ok_or(Fault::Damaged("kind"))?,
                state: PartyState::of(&state).ok_or(Fault::Damaged("state"))?,
                display_name: Some(kit_contract::PersonalText::new(names.join(" "))),
            });
        }
        Ok(all)
    }

    /// Destroys the keys, hashes and personal rows of a party (PTY-016).
    ///
    /// # Errors
    /// `WLT-1306` for another state than closed or prospect, or a legal hold.
    pub(crate) async fn erase_in(&self, tx: &mut Tx<'_>, party: PartyId) -> Result<(), Fault> {
        let outcome = tx.optional::<Erase>((row(party),)).await?;
        match outcome.as_ref().map(|(o,)| o.as_str()) {
            Some("erased") => {}
            Some("not_allowed") => return Err(PartyError::ErasureNotAllowed.into()),
            _ => return Err(PartyError::PartyNotFound.into()),
        }
        self.forget_keys(party);
        self.end_all(tx, party, "erased", false).await?;
        let event = PartyErased { party_id: party };
        self.tell(tx, party, PartyEvent::Erased(event)).await
    }

    /// Keeps what `consent` says about a legal hold.
    ///
    /// # Errors
    /// A fault of the database.
    pub async fn note_legal_hold(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        held: bool,
    ) -> Result<(), Fault> {
        tx.optional::<LegalHold>((row(party), held)).await?;
        Ok(())
    }

    /// Wraps the keys of up to `most` parties with the current key of the institution and
    /// says how many there were. No personal value is read. What is done is marked by its
    /// version, so a run after a crash goes on with the rest (PTY-013).
    ///
    /// # Errors
    /// `WLT-1305` without the key service; a fault of the database.
    pub async fn rewrap_keys(&self, tx: &mut Tx<'_>, most: u16) -> Result<usize, Fault> {
        let service = self.sealer.service();
        let version = service.version();
        let batch = tx.all::<RewrapBatch>((version, i64::from(most))).await?;
        let count = batch.len();
        for (id, contact, protected) in batch {
            let party = party_of(id)?;
            let (Some(contact), Some(protected)) = (contact, protected) else {
                return Err(Fault::Damaged("key"));
            };
            let boundary = Boundary::new("party.RewrapKeys", "send2", Moment::BeforeSending);
            self.boundaries.step_boundary(boundary);
            let new_contact = self
                .sealer
                .ask(service.rewrap(party, KeyKind::Contact, &contact))
                .await?;
            let boundary = Boundary::new("party.RewrapKeys", "send", Moment::BeforeSending);
            self.boundaries.step_boundary(boundary);
            let new_protected = self
                .sealer
                .ask(service.rewrap(party, KeyKind::Protected, &protected))
                .await?;
            let params = (
                id,
                &*contact,
                &*protected,
                &*new_contact,
                &*new_protected,
                version,
            );
            tx.optional::<Rewrap>(params).await?;
        }
        Ok(count)
    }
}
