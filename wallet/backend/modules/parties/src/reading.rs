// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading the data of a party: full values of registered fields, and the masked view
//! (PTY-040 to PTY-045). Every reading is recorded, and a refused field raises an alert.

use std::collections::BTreeMap;

use kit_contract::{Caller, Code, Language, PersonalText, Principal};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::keys::{DataKey, KeyKind};
use crate::module::row;
use crate::queries::{LogReading, RaiseAlert, ReadParty, Reveal};
use crate::registry::{ALL, Shown, shown};
use crate::seal::unseal;
use crate::{
    Fault, GetRequest, GetResponse, Parties, PartyAddress, PartyAddressPart,
    PartyBirthDatePrecision, PartyData, PartyError, PartyKind, PartyLevel, PartyState,
};

/// The columns of a party that a reading needs.
pub(crate) struct Head {
    pub(crate) kind: PartyKind,
    pub(crate) state: PartyState,
    pub(crate) level: PartyLevel,
    language: Option<String>,
    segment: Option<String>,
    findable: bool,
    precision: Option<String>,
    pub(crate) residence: Option<Vec<u8>>,
    pub(crate) dob: Option<Vec<u8>>,
    gender: Option<Vec<u8>>,
    contact: Vec<u8>,
    pub(crate) protected: Vec<u8>,
}

impl Head {
    pub(crate) fn exact_birth(&self) -> bool {
        self.precision.as_deref() == Some("day")
    }

    pub(crate) fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }
}

/// The head of a party and its two opened keys.
pub(crate) struct Opened {
    pub(crate) party: PartyId,
    pub(crate) head: Head,
    pub(crate) contact: std::sync::Arc<DataKey>,
    pub(crate) protected: std::sync::Arc<DataKey>,
}

/// The fields to give and how.
pub(crate) type Wanted = BTreeMap<String, Shown>;

/// A name part: the first letters and a mark.
pub(crate) fn mask(part: &str) -> String {
    let shown = if part.chars().count() > 2 { 2 } else { 1 };
    let start: String = part.chars().take(shown).collect();
    format!("{start}•")
}

pub(crate) fn mask_words(text: &str) -> String {
    text.split_whitespace()
        .map(mask)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Only the last two digits.
pub(crate) fn mask_phone(number: &str) -> String {
    let last: String = number.chars().rev().take(2).collect();
    format!("•••• {}", last.chars().rev().collect::<String>())
}

/// Only the first letter; the domain says where the person works or lives.
pub(crate) fn mask_email(email: &str) -> String {
    let first: String = email.chars().take(1).collect();
    format!("{first}•••@•••")
}

pub(crate) fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

pub(crate) fn codes(text: Option<&str>) -> Result<Option<Code>, Fault> {
    text.map(code).transpose()
}

pub(crate) fn personal(text: String) -> PersonalText {
    PersonalText::new(text)
}

/// Whether a person may change the data of the party: itself, or one it manages, as guardian or
/// with the right of the table of `business` §10.2.
pub(crate) fn manages(caller: &Principal, party: &str) -> bool {
    caller.party().is_some_and(|p| p.to_string() == party)
        || caller.acting_for().is_some_and(|a| {
            a.whom().as_str() == party && (a.holds("manage") || a.holds("company.manage"))
        })
}

/// The party that a person calls for: itself, or the one it acts for.
pub(crate) fn own(caller: &Principal, party: PartyId) -> bool {
    caller.party() == Some(party)
        || caller
            .acting_for()
            .and_then(|a| PartyId::parse(a.whom().as_str()).ok())
            == Some(party)
}

impl Parties {
    pub(crate) async fn head(&self, tx: &mut Tx<'_>, party: PartyId) -> Result<Head, Fault> {
        let found = tx.optional::<ReadParty>((row(party),)).await?;
        let Some(r) = found else {
            return Err(PartyError::PartyNotFound.into());
        };
        let (kind, state, level, language, segment, findable) = (r.0, r.1, r.2, r.3, r.4, r.5);
        let (precision, residence, dob, gender) = (r.6, r.7, r.8, r.9);
        let (Some(contact), Some(protected)) = (r.10, r.11) else {
            return Err(PartyError::PartyNotFound.into());
        };
        Ok(Head {
            kind: PartyKind::of(&kind).ok_or(Fault::Damaged("kind"))?,
            state: PartyState::of(&state).ok_or(Fault::Damaged("state"))?,
            level: PartyLevel::of(&level).ok_or(Fault::Damaged("level"))?,
            language,
            segment,
            findable,
            precision,
            residence,
            dob,
            gender,
            contact,
            protected,
        })
    }

    pub(crate) async fn opened(&self, tx: &mut Tx<'_>, party: PartyId) -> Result<Opened, Fault> {
        let head = self.head(tx, party).await?;
        let contact = self
            .sealer
            .open(party, KeyKind::Contact, &head.contact)
            .await?;
        let protected = self
            .sealer
            .open(party, KeyKind::Protected, &head.protected)
            .await?;
        Ok(Opened {
            party,
            head,
            contact,
            protected,
        })
    }

    /// Full values of the fields that are registered for the caller and the purpose.
    ///
    /// # Errors
    /// `WLT-1312` for any other field, `WLT-1313` above the daily limit of staff.
    pub(crate) async fn get_in(
        &self,
        ctx: &mut Context,
        caller: &Principal,
        request: &GetRequest,
    ) -> Result<GetResponse, Fault> {
        let name = caller.name();
        let boundary = Boundary::new("party.GetIn", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let result = ctx
            .transaction_boxed(Cause::operation("party.Get"), |tx| {
                let name = &name;
                Box::pin(async move { self.get_within(tx, caller, name, request).await })
            })
            .await;
        match result {
            Err(Fault::Refused(PartyError::FieldNotPermitted)) => {
                self.alert(ctx, "field_not_permitted", &name, "party.Get")
                    .await?;
                Err(PartyError::FieldNotPermitted.into())
            }
            Err(Fault::Refused(PartyError::RevealLimitReached)) => {
                self.alert(ctx, "reveal_limit", &name, "party.Get").await?;
                Err(PartyError::RevealLimitReached.into())
            }
            other => other,
        }
    }

    pub(crate) async fn alert(
        &self,
        ctx: &mut Context,
        kind: &'static str,
        principal: &str,
        operation: &'static str,
    ) -> Result<(), Fault> {
        let boundary = Boundary::new("party.Alert", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("party.Alert"), |tx| {
            Box::pin(async move {
                tx.optional::<RaiseAlert>((kind, principal, operation))
                    .await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    fn wanted(caller: &Principal, request: &GetRequest, kind: PartyKind) -> Result<Wanted, Fault> {
        let refused = || Fault::Refused(PartyError::FieldNotPermitted);
        let organisation = kind == PartyKind::Organisation;
        let mut wanted = Wanted::new();
        for field in &request.fields {
            let field = field.as_str();
            let how = match caller.calling_module() {
                Some(module) => shown(module, request.purpose.as_str(), field, organisation),
                None => ALL.contains(&field).then_some(Shown::Full),
            };
            wanted.insert(field.to_owned(), how.ok_or_else(refused)?);
        }
        if wanted.is_empty() {
            return Err(Fault::field("fields"));
        }
        Ok(wanted)
    }

    async fn get_within(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        principal: &str,
        request: &GetRequest,
    ) -> Result<GetResponse, Fault> {
        let party = self.survivor(tx, request.party_id).await?;
        match caller.caller() {
            Caller::System | Caller::Staff => {}
            Caller::Customer if caller.party() == Some(party) => {}
            _ => return Err(PartyError::PartyNotFound.into()),
        }
        let head = self.head(tx, party).await?;
        let wanted = Self::wanted(caller, request, head.kind)?;
        self.record(tx, caller, principal, party, &wanted, request)
            .await?;
        let data = self.data(tx, party, &wanted).await?;
        Ok(GetResponse {
            party_id: party,
            data,
        })
    }

    async fn record(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        principal: &str,
        party: PartyId,
        wanted: &Wanted,
        request: &GetRequest,
    ) -> Result<(), Fault> {
        let fields: Vec<String> = wanted.keys().cloned().collect();
        let purpose = request.purpose.as_str();
        let reason = request.reason_code.as_ref().map(Code::as_str);
        if caller.caller() != Caller::Staff {
            let ids = [row(party)];
            let params = (
                &ids[..],
                "party.Get",
                principal,
                Some(purpose),
                reason.unwrap_or(purpose),
                &fields[..],
            );
            tx.optional::<LogReading>(params).await?;
            return Ok(());
        }
        let reason = reason.ok_or(Fault::field("reason_code"))?;
        let params = (
            row(party),
            principal,
            purpose,
            reason,
            &fields[..],
            &*self.settings.time_zone,
            i64::from(self.settings.staff_reveal_daily_max),
        );
        match tx.optional::<Reveal>(params).await? {
            Some((outcome,)) if outcome == "done" => Ok(()),
            _ => Err(PartyError::RevealLimitReached.into()),
        }
    }

    /// The data of a party, only the fields that are wanted.
    async fn data(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        wanted: &Wanted,
    ) -> Result<PartyData, Fault> {
        let opened = self.opened(tx, party).await?;
        let mut data = Self::plain(&opened, wanted)?;
        if wanted.contains_key("names") || wanted.contains_key("name_display") {
            data.names = self.names(tx, &opened, wanted).await?;
        }
        if ["phone", "email", "address"]
            .iter()
            .any(|f| wanted.contains_key(*f))
        {
            data.contacts = self.contacts(tx, &opened, wanted).await?;
        }
        if wanted.contains_key("identity_number") {
            data.identity_numbers = self.numbers(tx, &opened).await?;
        }
        if wanted.contains_key("documents") {
            data.documents = self.documents(tx, &opened).await?;
        }
        if opened.head.kind == PartyKind::Organisation && wanted.contains_key("beneficial_owners") {
            data.beneficial_owners = self.owners(tx, opened.party).await?;
        }
        if opened.head.kind == PartyKind::Organisation {
            data.organisation = self.organisation(tx, &opened, wanted).await?;
        }
        Ok(data)
    }

    fn plain(opened: &Opened, wanted: &Wanted) -> Result<PartyData, Fault> {
        let (head, party) = (&opened.head, opened.party);
        let has = |field: &str| wanted.contains_key(field);
        let open = |field: &str, place: &str, value: &Option<Vec<u8>>| {
            let value = value.as_deref().filter(|_| has(field));
            value
                .map(|v| unseal(&opened.protected, party, place, v))
                .transpose()
        };
        let dob = open("date_of_birth", "party.dob", &head.dob)?;
        let precision = head.precision.as_deref().filter(|_| dob.is_some());
        let language = head.language.as_deref().filter(|_| has("language"));
        let language = language
            .map(|l| Language::parse(l).map_err(|_| Fault::Damaged("language")))
            .transpose()?;
        Ok(PartyData {
            kind: has("kind").then_some(head.kind),
            state: has("state").then_some(head.state),
            level: has("level").then_some(head.level),
            language,
            segment: codes(head.segment.as_deref().filter(|_| has("segment")))?,
            residence_country: open("residence_country", "party.residence", &head.residence)?
                .map(personal),
            date_of_birth: dob.map(personal),
            birth_date_precision: precision.and_then(PartyBirthDatePrecision::of),
            gender: codes(open("gender", "party.gender", &head.gender)?.as_deref())?,
            findable: has("findable").then_some(head.findable),
            tax_residence: Vec::new(),
            tax_number: None,
            face_ref: None,
            photo_ref: None,
            names: Vec::new(),
            organisation: None,
            contacts: Vec::new(),
            documents: Vec::new(),
            identity_numbers: Vec::new(),
            beneficial_owners: Vec::new(),
        })
    }
}

/// The parts of a stored address.
pub(crate) fn address_of(text: &str) -> Result<PartyAddress, Fault> {
    let parts = text.lines().map(|line| {
        let (part, value) = line.split_once('=').ok_or(Fault::Damaged("address"))?;
        Ok(PartyAddressPart {
            part: code(part)?,
            value: personal(value.to_owned()),
        })
    });
    Ok(PartyAddress {
        parts: parts.collect::<Result<_, Fault>>()?,
    })
}
