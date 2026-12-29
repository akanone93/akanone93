// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Beneficial owners, nominees and identity documents (PTY-070 to PTY-073).

use crate::reading::manages;
use kit_contract::{Caller, Module, Principal, UuidText};
use kit_db::{RowId, Tx};
use kit_ids::{CalendarDate, Instant, PartyId, VerificationId};
use kit_money::Ppm;

use crate::contacts::uuid;
use crate::keys::KeyKind;
use crate::module::{party_of, row};
use crate::queries::{
    AddDocumentRow, AdvanceDocuments, PutNomineeRow, ReadDocuments, ReadOwners, ReadRelation,
    SetHoldings,
};
use crate::reading::{Opened, code, personal};
use crate::register::clear;
use crate::seal::{seal, unseal};
use crate::{
    AddDocumentRequest, AddDocumentResponse, Fault, Parties, PartyControl, PartyDocument,
    PartyDocumentExpired, PartyDocumentExpiring, PartyDocumentSource, PartyDocumentState,
    PartyError, PartyEvent, PartyOwner, PutNomineeRequest, PutNomineeResponse, SetOwnershipRequest,
    SetOwnershipResponse,
};

/// How many organisations a chain of owners may pass.
const DEPTH: i32 = 10;

/// The columns of the holdings of one call.
#[derive(Default)]
struct Holdings {
    holders: Vec<RowId>,
    controls: Vec<String>,
    shares: Vec<i32>,
    evidence: Vec<Vec<u8>>,
}

fn may(caller: &Principal, modules: &[Module]) -> Result<(), Fault> {
    let module = caller.calling_module();
    if caller.caller() == Caller::Staff || module.is_some_and(|m| modules.contains(&m)) {
        Ok(())
    } else {
        Err(PartyError::CallerNotAllowed.into())
    }
}

fn is_person(caller: &Principal) -> bool {
    caller.party().is_some() && caller.calling_module().is_none()
}

fn day(text: Option<&str>, field: &'static str) -> Result<Option<String>, Fault> {
    text.map(|t| {
        let date = CalendarDate::parse(t).map_err(|_| Fault::field(field))?;
        Ok(date.to_string())
    })
    .transpose()
}

impl Parties {
    /// The direct holdings of the request, checked and sealed.
    async fn holdings(
        &self,
        tx: &mut Tx<'_>,
        organisation: PartyId,
        request: &SetOwnershipRequest,
    ) -> Result<Holdings, Fault> {
        let key = self
            .locked_key(tx, organisation, KeyKind::Protected)
            .await?;
        let mut all = Holdings::default();
        let mut total = 0_i64;
        for owner in &request.owners {
            let holder = self.survivor(tx, owner.person_id).await?;
            if holder == organisation {
                return Err(PartyError::RelationNotValid.into());
            }
            let proof: Vec<&str> = owner.evidence.iter().map(clear).collect();
            if proof.is_empty() {
                return Err(PartyError::ProofMissing.into());
            }
            let control = owner.control.code();
            let mut named = all.holders.iter().zip(&all.controls);
            if named.any(|(h, c)| *h == row(holder) && c == control) {
                return Err(Fault::field("owners"));
            }
            if owner.control == PartyControl::Share {
                total = total.saturating_add(i64::from(owner.share.parts()));
            }
            all.holders.push(row(holder));
            all.controls.push(control.to_owned());
            all.shares.push(owner.share.parts());
            let proof = proof.join("\n");
            all.evidence
                .push(seal(&key, organisation, "holding.evidence", &proof)?);
        }
        if total > 1_000_000 {
            return Err(Fault::field("share"));
        }
        Ok(all)
    }

    /// Replaces the direct holdings of an organisation and answers who owns it.
    ///
    /// # Errors
    /// `WLT-1315` for a cycle, `WLT-1301` when nobody reaches the threshold and no senior
    /// manager is named.
    pub(crate) async fn set_ownership_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &SetOwnershipRequest,
    ) -> Result<SetOwnershipResponse, Fault> {
        let organisation = self.survivor(tx, request.organisation_id).await?;
        if is_person(caller) {
            if !manages(caller, &organisation.to_string()) {
                return Err(PartyError::PartyNotFound.into());
            }
        } else {
            may(
                caller,
                &[
                    Module::Business,
                    Module::Onboarding,
                    Module::Merchants,
                    Module::Agents,
                ],
            )?;
        }
        if request.owners.is_empty() || request.owners.len() > 100 {
            return Err(Fault::field("owners"));
        }
        let all = self.holdings(tx, organisation, request).await?;
        let params = (
            row(organisation),
            &all.holders[..],
            &all.controls[..],
            &all.shares[..],
            &all.evidence[..],
            self.settings.owner_threshold,
            DEPTH,
        );
        let outcome = tx.optional::<SetHoldings>(params).await?;
        match outcome.as_ref().map(|(o,)| o.as_str()) {
            Some("done") => {}
            Some("cycle" | "deep") => return Err(PartyError::RelationNotValid.into()),
            Some("no_manager") => return Err(Fault::field("owners")),
            _ => return Err(PartyError::PartyNotFound.into()),
        }
        self.tell_changed(tx, organisation, &["beneficial_owners".to_owned()])
            .await?;
        Ok(SetOwnershipResponse {
            organisation_id: organisation,
            beneficial_owners: self.owners(tx, organisation).await?,
        })
    }

    pub(crate) async fn owners(
        &self,
        tx: &mut Tx<'_>,
        organisation: PartyId,
    ) -> Result<Vec<PartyOwner>, Fault> {
        let params = (row(organisation), self.settings.owner_threshold);
        let mut all = Vec::new();
        for (person, share, path, control, checked) in tx.all::<ReadOwners>(params).await? {
            let chain = path.split([' ', ',', '{', '}']).filter(|p| !p.is_empty());
            let chain = chain.map(|p| {
                let hex = p.replace('-', "");
                let value = u128::from_str_radix(&hex, 16).map_err(|_| Fault::Damaged("path"))?;
                party_of(RowId::new(value.to_be_bytes()))
            });
            all.push(PartyOwner {
                person_id: party_of(person)?,
                share: Ppm::new(share).map_err(|_| Fault::Damaged("share"))?,
                path: chain.collect::<Result<_, _>>()?,
                control: PartyControl::of(&control).ok_or(Fault::Damaged("control"))?,
                evidence: Vec::new(),
                checked_at: Some(Instant::parse(&checked).map_err(|_| Fault::Damaged("time"))?),
            });
        }
        Ok(all)
    }

    /// Records order and share of a nominee. A person names only its own nominees.
    ///
    /// # Errors
    /// `WLT-1300` for the relation of others, `WLT-1301` for a taken place or too high a
    /// share.
    pub(crate) async fn put_nominee_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &PutNomineeRequest,
    ) -> Result<PutNomineeResponse, Fault> {
        let id = RowId::new(request.relation_id.to_bytes());
        let found = tx.optional::<ReadRelation>((id,)).await?;
        let stored = found.filter(|r| r.1 == "nominee_of");
        let stored = stored.ok_or(PartyError::PartyNotFound)?;
        let party = PartyId::parse(&stored.3).map_err(|_| Fault::Damaged("party"))?;
        if is_person(caller) {
            if !manages(caller, &party.to_string()) {
                return Err(PartyError::PartyNotFound.into());
            }
        } else {
            may(caller, &[Module::Wallets, Module::Onboarding])?;
        }
        let place = i32::try_from(request.order).ok();
        let place = place.filter(|p| (1..=20).contains(p));
        let place = place.ok_or(Fault::field("order"))?;
        let share = request.share.parts();
        if !(1..=1_000_000).contains(&share) {
            return Err(Fault::field("share"));
        }
        let key = self.locked_key(tx, party, KeyKind::Protected).await?;
        let relationship = request.relationship.as_ref().map(clear);
        let relationship = relationship
            .map(|r| seal(&key, party, "nominee.relationship", r))
            .transpose()?;
        let params = (id, place, share, relationship.as_deref());
        let outcome = tx.optional::<PutNomineeRow>(params).await?;
        match outcome.as_ref().map(|(o,)| o.as_str()) {
            Some("done") => Ok(PutNomineeResponse {
                relation_id: request.relation_id,
            }),
            Some("order") => Err(Fault::field("order")),
            Some("share") => Err(Fault::field("share")),
            _ => Err(PartyError::StateNotAllowed.into()),
        }
    }

    /// Records an identity document; an older one of its type is replaced.
    ///
    /// # Errors
    /// `WLT-1301` for a value outside its format or a document that has expired.
    pub(crate) async fn add_document_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &AddDocumentRequest,
    ) -> Result<AddDocumentResponse, Fault> {
        may(caller, &[Module::Onboarding])?;
        let party = self.survivor(tx, request.party_id).await?;
        let document = &request.document;
        let number = crate::normal::text(clear(&document.number), "number")?;
        let compared = crate::normal::number(number)?;
        let country = document.issuing_country.as_str();
        crate::normal::country(country, "issuing_country")?;
        let (issued, expires) = self.days(document)?;
        let key = self.locked_key(tx, party, KeyKind::Protected).await?;
        let sealed = |place: &str, value: Option<&str>| {
            value.map(|v| seal(&key, party, place, v)).transpose()
        };
        let number = seal(&key, party, "document.number", number)?;
        let images: Vec<&str> = document.image_refs.iter().map(clear).collect();
        let images = (!images.is_empty()).then(|| images.join("\n"));
        let images = sealed("document.images", images.as_deref())?;
        let issued = sealed("document.issued_on", issued.as_deref())?;
        let until = sealed("document.expires_on", expires.as_deref())?;
        let kind = document.r#type.as_str();
        let hash = self.sealer.hash(&["document", kind, country, &compared]);
        let id = self.new_row();
        let verification = document.verification_id.as_ref().map(ToString::to_string);
        let schedule = format!(
            "{} {} {} {}",
            &*self.settings.time_zone,
            self.settings.document_reminder_days,
            self.settings.document_grace_days,
            expires.unwrap_or_default(),
        );
        let params = (
            id,
            row(party),
            kind,
            &*number,
            &*hash,
            country,
            issued.as_deref(),
            until.as_deref(),
            document.source.code(),
            verification.as_deref(),
            images.as_deref(),
            &*schedule,
        );
        let outcome = tx.optional::<AddDocumentRow>(params).await?;
        if outcome.is_none_or(|(o,)| o != "done") {
            return Err(PartyError::PartyNotFound.into());
        }
        self.tell_changed(tx, party, &["documents".to_owned()])
            .await?;
        Ok(AddDocumentResponse {
            party_id: party,
            document_id: UuidText::parse(&uuid(id)).map_err(|_| Fault::Damaged("document"))?,
        })
    }

    /// The day of issue and of expiry; a document that has expired is not recorded.
    fn days(&self, document: &PartyDocument) -> Result<(Option<String>, Option<String>), Fault> {
        let issued = day(document.issued_on.as_ref().map(clear), "issued_on")?;
        let expires = day(document.expires_on.as_ref().map(clear), "expires_on")?;
        let today: String = self.clock.now().to_string().chars().take(10).collect();
        if expires.as_ref().is_some_and(|e| *e < today) {
            return Err(Fault::field("expires_on"));
        }
        Ok((issued, expires))
    }

    pub(crate) async fn documents(
        &self,
        tx: &mut Tx<'_>,
        opened: &Opened,
    ) -> Result<Vec<PartyDocument>, Fault> {
        let open = |place: &str, value: Option<Vec<u8>>| {
            value
                .map(|v| unseal(&opened.protected, opened.party, place, &v))
                .transpose()
        };
        let mut all = Vec::new();
        for r in tx.all::<ReadDocuments>((row(opened.party),)).await? {
            let (id, kind, number, country, issued, expires) = (r.0, r.1, r.2, r.3, r.4, r.5);
            let (source, verification, images, state) = (r.6, r.7, r.8, r.9);
            let number = open("document.number", Some(number))?;
            let images = open("document.images", images)?.unwrap_or_default();
            all.push(PartyDocument {
                document_id: Some(
                    UuidText::parse(&uuid(id)).map_err(|_| Fault::Damaged("document"))?,
                ),
                r#type: code(&kind)?,
                number: personal(number.unwrap_or_default()),
                issuing_country: kit_contract::Country::parse(&country)
                    .map_err(|_| Fault::Damaged("country"))?,
                issued_on: open("document.issued_on", issued)?.map(personal),
                expires_on: open("document.expires_on", expires)?.map(personal),
                source: PartyDocumentSource::of(&source).ok_or(Fault::Damaged("source"))?,
                verification_id: verification
                    .map(|v| VerificationId::parse(&v).map_err(|_| Fault::Damaged("verification")))
                    .transpose()?,
                image_refs: images.lines().map(|l| personal(l.to_owned())).collect(),
                state: PartyDocumentState::of(&state),
            });
        }
        Ok(all)
    }

    /// Tells once that a document expires and once that it was not replaced (PTY-073).
    pub(crate) async fn advance_documents(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        let now = self.clock.now().to_string();
        for (party, kind, event) in tx.all::<AdvanceDocuments>((&now,)).await? {
            let party_id = party_of(party)?;
            let document_type = code(&kind)?;
            let event = if event == "expiring" {
                PartyEvent::DocumentExpiring(PartyDocumentExpiring {
                    party_id,
                    document_type,
                })
            } else {
                PartyEvent::DocumentExpired(PartyDocumentExpired {
                    party_id,
                    document_type,
                })
            };
            self.tell(tx, party_id, event).await?;
        }
        Ok(())
    }
}
