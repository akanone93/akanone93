// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The register: new parties, identity numbers, levels and states.

use kit_contract::{Admitted, Code, EntityRef, Module, PersonalText};
use kit_db::Tx;
use kit_ids::PartyId;

use crate::keys::{DataKey, KeyKind};
use crate::module::row;
use crate::queries::{
    AddNames, AddOrganisation, CreateParty, DetectDuplicates, IdentityChecked, IdentityNumber,
    LockParty, SetLevel, SetStatus, UpdateParty,
};
use crate::seal::seal;
use crate::{
    CreateRequest, CreateResponse, Fault, Parties, PartyBirthDatePrecision, PartyChanged,
    PartyError, PartyEvent, PartyKind, PartyLevelChanged, PartyName, PartyOrganisation, PartyState,
    PartyStatusChanged, SetIdentityNumberRequest, SetIdentityNumberResponse, SetLevelRequest,
    SetLevelResponse, SetStatusRequest, SetStatusResponse, Stored, op,
};

/// The keys of a party that is being created.
struct NewKeys {
    contact: (DataKey, Vec<u8>),
    protected: (DataKey, Vec<u8>),
}

/// The sealed names of a person, one column each.
#[derive(Default)]
struct Names {
    scripts: Vec<String>,
    columns: [Vec<Option<Vec<u8>>>; 6],
    verified: Vec<bool>,
    sources: Vec<Option<String>>,
    hashes: Vec<Vec<u8>>,
}

pub(crate) fn clear(value: &PersonalText) -> &str {
    value.reveal_for(&Stored).as_str()
}

fn sealed_optional(
    key: &DataKey,
    party: PartyId,
    place: &str,
    value: Option<&str>,
) -> Result<Option<Vec<u8>>, Fault> {
    value
        .map(|value| seal(key, party, place, value))
        .transpose()
}

fn fits(request: &CreateRequest) -> Result<(), Fault> {
    let person = request.kind == PartyKind::Person;
    if person != request.organisation.is_none() {
        return Err(Fault::field("organisation"));
    }
    if person == request.names.is_empty() {
        return Err(Fault::field("names"));
    }
    if !person && (request.date_of_birth.is_some() || request.gender.is_some()) {
        return Err(Fault::field("date_of_birth"));
    }
    for name in &request.names {
        if name.given.is_none() {
            return Err(Fault::field("given"));
        }
        let preferred = name.preferred.as_ref();
        let parts = [&name.given, &name.fathers, &name.grandfathers, &name.family];
        for text in parts.into_iter().chain([&name.preferred]).flatten() {
            let field = if Some(text) == preferred {
                "preferred"
            } else {
                "names"
            };
            crate::normal::text(clear(text), field)?;
        }
    }
    if let Some(organisation) = &request.organisation {
        crate::normal::text(clear(&organisation.legal_name), "legal_name")?;
        let number = organisation.registration_number.as_ref().map(clear);
        number.map(crate::normal::number).transpose()?;
    }
    let mut scripts: Vec<_> = request.names.iter().map(|name| name.script).collect();
    scripts.dedup();
    if scripts.len() != request.names.len() || scripts.len() > 2 {
        return Err(Fault::field("names"));
    }
    Ok(())
}

impl Parties {
    pub(crate) fn today(&self) -> String {
        let now = self.clock.now().to_string();
        now.chars().take(10).collect()
    }

    /// Creates a person or an organisation in `prospect`.
    ///
    /// # Errors
    /// `WLT-1301` for a value outside its format, `WLT-1305` without the key service.
    pub(crate) async fn create_in(
        &self,
        tx: &mut Tx<'_>,
        request: &CreateRequest,
    ) -> Result<CreateResponse, Fault> {
        fits(request)?;
        if let Some(script) = self.settings.payment_script
            && request.kind == PartyKind::Person
            && !request.names.iter().any(|n| n.script == script)
        {
            return Err(Fault::field("names"));
        }
        let party = PartyId::new(&*self.clock, &*self.random);
        let service = self.sealer.service();
        let keys = NewKeys {
            contact: self
                .sealer
                .ask(service.create(party, KeyKind::Contact))
                .await?,
            protected: self
                .sealer
                .ask(service.create(party, KeyKind::Protected))
                .await?,
        };
        self.insert_party(tx, party, &keys, request).await?;
        self.open_to_contacts(tx, party, request).await?;
        if let Some(organisation) = &request.organisation {
            self.insert_organisation(tx, party, &keys, organisation)
                .await?;
        } else {
            self.insert_names(tx, party, &keys.contact.0, &request.names)
                .await?;
        }
        let created = crate::PartyCreated {
            party_id: party,
            kind: request.kind,
        };
        self.tell(tx, party, PartyEvent::Created(created)).await?;
        let found = tx.optional::<DetectDuplicates>((row(party),)).await?;
        Ok(CreateResponse {
            party_id: party,
            suspected_duplicate: found.is_some_and(|(found,)| found == "true"),
        })
    }

    /// Lets phone contacts find a new person where the place has chosen it
    /// (`party.findableDefault`): only one whose day of birth shows an adult. Strangers with the
    /// number of a child, or of somebody whose age is not known, learn nothing.
    async fn open_to_contacts(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        request: &CreateRequest,
    ) -> Result<(), Fault> {
        let asked = self.settings.findable_default && request.kind == PartyKind::Person;
        if !asked || request.date_of_birth.is_none() {
            return Ok(());
        }
        match self.of_age(tx, party).await {
            Ok(true) => {}
            Ok(false) | Err(Fault::Refused(PartyError::StateNotAllowed)) => return Ok(()),
            Err(fault) => return Err(fault),
        }
        let params = (
            row(party),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(true),
        );
        let changed = tx.optional::<UpdateParty>(params).await?;
        changed.map(|_| ()).ok_or(Fault::Damaged("party"))
    }

    async fn insert_party(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        keys: &NewKeys,
        request: &CreateRequest,
    ) -> Result<(), Fault> {
        let key = &keys.protected.0;
        let country = request.residence_country.as_ref().map(clear);
        country
            .map(|code| crate::normal::country(code, "residence_country"))
            .transpose()?;
        let birth = request.date_of_birth.as_ref();
        let birth = birth
            .map(|d| crate::normal::birth_date(clear(d), &self.today()))
            .transpose()?;
        let precision = birth.as_ref().map(|_| {
            request
                .birth_date_precision
                .unwrap_or(PartyBirthDatePrecision::Day)
        });
        let exact = precision == Some(PartyBirthDatePrecision::Day);
        let hash = birth
            .as_deref()
            .filter(|_| exact)
            .map(|d| self.sealer.hash(&["birth", d]));
        let residence = sealed_optional(key, party, "party.residence", country)?;
        let dob = sealed_optional(key, party, "party.dob", birth.as_deref())?;
        let gender = request.gender.as_ref().map(Code::as_str);
        let gender = sealed_optional(key, party, "party.gender", gender)?;
        tx.optional::<CreateParty>((
            row(party),
            request.kind.code(),
            request
                .language
                .as_ref()
                .map(kit_contract::Language::as_str),
            request.segment.as_ref().map(Code::as_str),
            precision.map(PartyBirthDatePrecision::code),
            &keys.contact.1,
            &keys.protected.1,
            self.sealer.service().version(),
            residence.as_deref(),
            dob.as_deref(),
            gender.as_deref(),
            hash.as_deref(),
        ))
        .await?;
        Ok(())
    }

    fn sealed_names(
        &self,
        party: PartyId,
        key: &DataKey,
        names: &[PartyName],
    ) -> Result<Names, Fault> {
        let mut all = Names::default();
        for name in names {
            let pieces = [&name.given, &name.fathers, &name.grandfathers, &name.family]
                .map(|part| part.as_ref().map(clear));
            let [given, second, third, family] = pieces;
            for text in pieces.into_iter().flatten() {
                let hashed = crate::normal::name_parts(text);
                all.hashes
                    .extend(hashed.iter().map(|p| self.sealer.hash(&["name", p])));
            }
            let preferred = name.preferred.as_ref().map(clear);
            let display = pieces.into_iter().flatten().collect::<Vec<_>>().join(" ");
            let values = [given, second, third, family, Some(&*display), preferred];
            let places = [
                "given",
                "fathers",
                "grandfathers",
                "family",
                "display",
                "preferred",
            ];
            for ((column, value), place) in all.columns.iter_mut().zip(values).zip(places) {
                let place = format!("name.{place}");
                column.push(sealed_optional(key, party, &place, value)?);
            }
            all.scripts.push(name.script.code().to_owned());
            all.verified.push(name.verified);
            all.sources
                .push(name.source.as_ref().map(|s| s.as_str().to_owned()));
        }
        Ok(all)
    }

    async fn insert_names(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        key: &DataKey,
        names: &[PartyName],
    ) -> Result<(), Fault> {
        let all = self.sealed_names(party, key, names)?;
        let [given, fathers, grandfathers, family, display, preferred] = &all.columns;
        tx.optional::<AddNames>((
            row(party),
            &all.scripts,
            given,
            fathers,
            grandfathers,
            family,
            display,
            preferred,
            &all.verified,
            &all.sources,
            &all.hashes,
        ))
        .await?;
        Ok(())
    }

    async fn insert_organisation(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        keys: &NewKeys,
        of: &PartyOrganisation,
    ) -> Result<(), Fault> {
        let legal = clear(&of.legal_name);
        let legal = seal(&keys.contact.0, party, "organisation.legal_name", legal)?;
        let key = &keys.protected.0;
        let trade = of.trade_name.as_ref().map(clear);
        let trade = sealed_optional(&keys.contact.0, party, "organisation.trade_name", trade)?;
        let number = of.registration_number.as_ref().map(clear);
        let hash = number.map(crate::normal::number).transpose()?;
        let hash = hash.map(|n| self.sealer.hash(&["registration", &n]));
        let place = "organisation.registration_number";
        let number = sealed_optional(key, party, place, number)?;
        let date = of.registration_date.as_ref().map(clear);
        let date = sealed_optional(key, party, "organisation.registration_date", date)?;
        tx.optional::<AddOrganisation>((
            row(party),
            &legal,
            trade.as_deref(),
            number.as_deref(),
            hash.as_deref(),
            of.legal_form.as_ref().map(Code::as_str),
            date.as_deref(),
            of.activity_code.as_ref().map(Code::as_str),
            of.verified,
            of.source.as_ref().map(Code::as_str),
        ))
        .await?;
        Ok(())
    }

    /// The protected or contact key of a party that is locked for a change.
    pub(crate) async fn locked_key(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        kind: KeyKind,
    ) -> Result<std::sync::Arc<DataKey>, Fault> {
        let found = tx.optional::<LockParty>((row(party),)).await?;
        let wrapped = found.and_then(|(_, _, contact, protected)| match kind {
            KeyKind::Contact => contact,
            KeyKind::Protected => protected,
        });
        let wrapped = wrapped.ok_or(PartyError::PartyNotFound)?;
        self.sealer.open(party, kind, &wrapped).await
    }

    /// Records the number of a register.
    ///
    /// # Errors
    /// `WLT-1309` when another party holds it, without saying which.
    pub(crate) async fn set_identity_number_in(
        &self,
        tx: &mut Tx<'_>,
        actor: &str,
        request: &SetIdentityNumberRequest,
    ) -> Result<SetIdentityNumberResponse, Fault> {
        let (party, given) = (request.party_id, &request.identity_number);
        let number = clear(&given.number);
        crate::normal::text(number, "number")?;
        let register = given.register.as_str();
        let compared = crate::normal::number(number)?;
        let hash = self.sealer.hash(&["identity_number", register, &compared]);
        let key = self.locked_key(tx, party, KeyKind::Protected).await?;
        let sealed = seal(&key, party, "identity_number.number", number)?;
        let source = given.source.as_ref().map(Code::as_str);
        let params = (
            row(party),
            register,
            &*sealed,
            &*hash,
            given.verified,
            source,
            actor,
        );
        let outcome = tx.optional::<IdentityNumber>(params).await?;
        match outcome.as_ref().map(|(o,)| o.as_str()) {
            Some("done") => self.changed(tx, party, "identity_number").await?,
            Some("same") => {}
            Some("taken") => return Err(PartyError::IdentityAlreadyRegistered.into()),
            Some("locked") => return Err(PartyError::VerifiedFieldLocked.into()),
            _ => return Err(PartyError::PartyNotFound.into()),
        }
        Ok(SetIdentityNumberResponse {
            party_id: party,
            suspected_duplicate: false,
        })
    }

    pub(crate) async fn changed(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        field: &str,
    ) -> Result<(), Fault> {
        let field = Code::parse(field).map_err(|_| Fault::Damaged("field name"))?;
        let event = PartyChanged {
            party_id: party,
            fields: vec![field],
        };
        self.tell(tx, party, PartyEvent::Changed(event)).await
    }

    /// Changes the level; only `onboarding` may (PTY-006).
    ///
    /// # Errors
    /// `WLT-1303` for another caller, `WLT-1302` in a state without a level.
    pub(crate) async fn set_level_in(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetLevel>,
        request: &SetLevelRequest,
    ) -> Result<SetLevelResponse, Fault> {
        if admitted.principal().calling_module() != Some(Module::Onboarding) {
            return Err(PartyError::CallerNotAllowed.into());
        }
        let (party, level) = (request.party_id, request.level);
        let found = tx.optional::<SetLevel>((row(party), level.code())).await?;
        match found.as_ref().map(|(outcome, old)| (outcome.as_str(), old)) {
            Some(("done", old)) => {
                let old = crate::PartyLevel::of(old).ok_or(Fault::Damaged("level"))?;
                let event = PartyLevelChanged {
                    party_id: party,
                    old_level: old,
                    new_level: level,
                };
                self.tell(tx, party, PartyEvent::LevelChanged(event))
                    .await?;
            }
            Some(("same", _)) => {}
            Some(("state", _)) => return Err(PartyError::StateNotAllowed.into()),
            Some(("duplicate", _)) => return Err(PartyError::DuplicateUnderReview.into()),
            _ => return Err(PartyError::PartyNotFound.into()),
        }
        // The level of onboarding is the new identity check that PTY-093 waits for.
        let checked = tx.optional::<IdentityChecked>((row(party),)).await?;
        if checked.is_some_and(|(active,)| active) {
            self.tell_state(tx, party, ("restricted", "active"), None)
                .await?;
        }
        Ok(SetLevelResponse {
            party_id: party,
            level,
        })
    }

    /// Changes the state by the ways of parties.md §3.1.
    ///
    /// # Errors
    /// `WLT-1302` outside those ways; `WLT-0012` for staff without a second person for
    /// everything but a restriction.
    pub(crate) async fn set_status_in(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetStatus>,
        request: &SetStatusRequest,
    ) -> Result<SetStatusResponse, Fault> {
        let by_staff = admitted.principal().staff_id().is_some();
        if by_staff && request.state != PartyState::Restricted {
            let two = [
                kit_contract::Approval::FourEyes,
                kit_contract::Approval::Reason,
            ];
            admitted.demand(&two).map_err(Fault::General)?;
        }
        let (party, reason) = (request.party_id, request.reason_code.as_str());
        let source = request.source.map(crate::PartyRestrictionSource::code);
        let actor = admitted.principal().name();
        let params = (row(party), request.state.code(), source, reason, &*actor);
        let found = tx.optional::<SetStatus>(params).await?;
        let (outcome, old, new) = found.ok_or(Fault::Damaged("outcome"))?;
        match outcome.as_str() {
            "done" | "same" => {}
            "state" => return Err(PartyError::StateNotAllowed.into()),
            _ => return Err(PartyError::PartyNotFound.into()),
        }
        let state = PartyState::of(&new).ok_or(Fault::Damaged("state"))?;
        if outcome == "done" {
            let code = |text: &str| Code::parse(text).map_err(|_| Fault::Damaged("state"));
            let entity = EntityRef::parse(&party.to_string());
            let event = PartyStatusChanged {
                entity_id: entity.map_err(|_| Fault::Damaged("entity"))?,
                old_state: code(&old)?,
                new_state: code(&new)?,
                reason_code: Some(request.reason_code.clone()),
            };
            self.tell(tx, party, PartyEvent::StatusChanged(event))
                .await?;
        }
        Ok(SetStatusResponse {
            party_id: party,
            state,
        })
    }
}
