// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading the data of a party: full values of registered fields, and the masked view
//! (PTY-040 to PTY-045). Every reading is recorded, and a refused field raises an alert.

use std::collections::BTreeMap;

use kit_contract::{Caller, Code, Language, PersonalText, Principal, UuidText};
use kit_db::{Cause, Context, Tx};
use kit_ids::{Instant, PartyId};

use crate::contacts::uuid;
use crate::keys::{DataKey, KeyKind};
use crate::module::row;
use crate::queries::{
    LogReading, RaiseAlert, ReadContacts, ReadNames, ReadNumbers, ReadOrganisation, ReadParty,
    Reveal,
};
use crate::registry::{ALL, Shown, shown};
use crate::seal::unseal;
use crate::{
    Fault, GetMaskedRequest, GetMaskedResponse, GetRequest, GetResponse, Parties, PartyAddress,
    PartyAddressPart, PartyBirthDatePrecision, PartyContact, PartyContactMethod, PartyContactState,
    PartyContactType, PartyData, PartyError, PartyIdentityNumber, PartyKind, PartyLevel,
    PartyMasked, PartyName, PartyNameScript, PartyOrganisation, PartyState,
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
type Wanted = BTreeMap<String, Shown>;

/// A name part: the first letters and a mark.
pub(crate) fn mask(part: &str) -> String {
    let shown = if part.chars().count() > 2 { 2 } else { 1 };
    let start: String = part.chars().take(shown).collect();
    format!("{start}•")
}

fn mask_words(text: &str) -> String {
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
fn mask_email(email: &str) -> String {
    let first: String = email.chars().take(1).collect();
    format!("{first}•••@•••")
}

pub(crate) fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

fn codes(text: Option<&str>) -> Result<Option<Code>, Fault> {
    text.map(code).transpose()
}

pub(crate) fn personal(text: String) -> PersonalText {
    PersonalText::new(text)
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

    async fn alert(
        &self,
        ctx: &mut Context,
        kind: &'static str,
        principal: &str,
        operation: &'static str,
    ) -> Result<(), Fault> {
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
            self.settings.time_zone,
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

    /// All name parts, or only the display name, masked when the registry says so. A caller
    /// of payments gets the payment name of the pack (PTY-108).
    async fn names(
        &self,
        tx: &mut Tx<'_>,
        opened: &Opened,
        wanted: &Wanted,
    ) -> Result<Vec<PartyName>, Fault> {
        let mut rows = tx.all::<ReadNames>((row(opened.party),)).await?;
        let parts = wanted.contains_key("names");
        let masked = wanted.get("name_display") == Some(&Shown::Masked);
        if masked && let Some(script) = self.settings.payment_script {
            rows.retain(|r| r.0 == script.code());
        }
        let mut names = Vec::new();
        for (script, given, fathers, grandfathers, family, display, preferred, verified, source) in
            rows
        {
            let open = |wanted: bool, place: &str, value: Option<Vec<u8>>| {
                let value = value.filter(|_| wanted);
                value
                    .map(|v| unseal(&opened.contact, opened.party, place, &v).map(personal))
                    .transpose()
            };
            let display = display
                .map(|v| unseal(&opened.contact, opened.party, "name.display", &v))
                .transpose()?;
            let display = display.map(|d| if masked { mask_words(&d) } else { d });
            names.push(PartyName {
                script: PartyNameScript::of(&script).ok_or(Fault::Damaged("script"))?,
                given: open(parts, "name.given", given)?,
                fathers: open(parts, "name.fathers", fathers)?,
                grandfathers: open(parts, "name.grandfathers", grandfathers)?,
                family: open(parts, "name.family", family)?,
                display: display.map(personal),
                preferred: open(parts, "name.preferred", preferred)?,
                verified,
                source: codes(source.as_deref())?,
            });
        }
        Ok(names)
    }

    /// The primary phone and email that are verified, and the addresses.
    async fn contacts(
        &self,
        tx: &mut Tx<'_>,
        opened: &Opened,
        wanted: &Wanted,
    ) -> Result<Vec<PartyContact>, Fault> {
        let mut all: Vec<PartyContact> = Vec::new();
        for (id, kind, value, state, method, verified_at, primary) in
            tx.all::<ReadContacts>((row(opened.party),)).await?
        {
            let Some(how) = wanted.get(&kind) else {
                continue;
            };
            let kind = PartyContactType::of(&kind).ok_or(Fault::Damaged("type"))?;
            let state = PartyContactState::of(&state).ok_or(Fault::Damaged("state"))?;
            let address = kind == PartyContactType::Address;
            let taken = !address && all.iter().any(|c| c.r#type == kind);
            if taken || (!address && state != PartyContactState::Verified) {
                continue;
            }
            let key = if address {
                &opened.protected
            } else {
                &opened.contact
            };
            let text = unseal(key, opened.party, "contact.value", &value);
            let text = match text {
                Ok(text) => text,
                // A merge can seal an address of the alias with the contact key.
                Err(_) if address => {
                    unseal(&opened.contact, opened.party, "contact.value", &value)?
                }
                Err(fault) => return Err(fault),
            };
            let email = kind == PartyContactType::Email;
            let text = match how {
                Shown::Masked if email => mask_email(&text),
                Shown::Masked => mask_phone(&text),
                Shown::Full => text,
            };
            let verified_at = verified_at
                .map(|t| Instant::parse(&t).map_err(|_| Fault::Damaged("time")))
                .transpose()?;
            all.push(PartyContact {
                contact_id: UuidText::parse(&uuid(id)).map_err(|_| Fault::Damaged("contact"))?,
                r#type: kind,
                value: (!address).then(|| personal(text.clone())),
                address: address.then(|| address_of(&text)).transpose()?,
                state,
                verified_at,
                method: method.as_deref().and_then(PartyContactMethod::of),
                primary,
            });
        }
        Ok(all)
    }

    async fn numbers(
        &self,
        tx: &mut Tx<'_>,
        opened: &Opened,
    ) -> Result<Vec<PartyIdentityNumber>, Fault> {
        let mut all = Vec::new();
        for (register, number, verified, source) in
            tx.all::<ReadNumbers>((row(opened.party),)).await?
        {
            let number = unseal(
                &opened.protected,
                opened.party,
                "identity_number.number",
                &number,
            )?;
            all.push(PartyIdentityNumber {
                register: code(&register)?,
                number: personal(number),
                verified,
                source: codes(source.as_deref())?,
            });
        }
        Ok(all)
    }

    async fn organisation(
        &self,
        tx: &mut Tx<'_>,
        opened: &Opened,
        wanted: &Wanted,
    ) -> Result<Option<PartyOrganisation>, Fault> {
        let has = |field: &str| wanted.contains_key(field);
        let asked = ["legal_name", "registration_number", "activity_code"];
        if !asked.iter().any(|f| has(f)) {
            return Ok(None);
        }
        let found = tx
            .optional::<ReadOrganisation>((row(opened.party),))
            .await?;
        let Some((legal, trade, number, form, date, activity, verified, source)) = found else {
            return Ok(None);
        };
        let open = |key: &DataKey, place: &str, value: Option<Vec<u8>>| {
            value
                .map(|v| unseal(key, opened.party, place, &v).map(personal))
                .transpose()
        };
        let legal = open(&opened.contact, "organisation.legal_name", Some(legal))?;
        let legal = legal.filter(|_| has("legal_name"));
        let number = number.filter(|_| has("registration_number"));
        let trade = trade.filter(|_| has("legal_name"));
        let date = date.filter(|_| has("registration_number"));
        Ok(Some(PartyOrganisation {
            legal_name: legal.unwrap_or_else(|| personal("•".to_owned())),
            trade_name: open(&opened.contact, "organisation.trade_name", trade)?,
            registration_number: open(
                &opened.protected,
                "organisation.registration_number",
                number,
            )?,
            legal_form: codes(form.as_deref().filter(|_| has("legal_name")))?,
            registration_date: open(&opened.protected, "organisation.registration_date", date)?,
            activity_code: codes(activity.as_deref().filter(|_| has("activity_code")))?,
            verified,
            source: codes(source.as_deref())?,
        }))
    }

    /// Masked values only, without date of birth, identity number and address (PTY-041). A
    /// person sees only itself and the party it acts for.
    ///
    /// # Errors
    /// `WLT-1300` for an unknown party and for one of somebody else.
    pub(crate) async fn get_masked_in(
        &self,
        ctx: &mut Context,
        caller: &Principal,
        request: &GetMaskedRequest,
    ) -> Result<GetMaskedResponse, Fault> {
        let principal = caller.name();
        ctx.transaction_boxed(Cause::operation("party.GetMasked"), |tx| {
            let principal = &principal;
            Box::pin(async move {
                let party = self.survivor(tx, request.party_id).await?;
                let may =
                    matches!(caller.caller(), Caller::System | Caller::Staff) || own(caller, party);
                if !may {
                    return Err(PartyError::PartyNotFound.into());
                }
                let fields = ["name_display", "phone", "email", "language"].map(str::to_owned);
                let ids = [row(party)];
                let params = (
                    &ids[..],
                    "party.GetMasked",
                    &**principal,
                    caller.purpose(),
                    "masked_view",
                    &fields[..],
                );
                tx.optional::<LogReading>(params).await?;
                self.masked(tx, party).await
            })
        })
        .await
    }

    async fn masked(&self, tx: &mut Tx<'_>, party: PartyId) -> Result<GetMaskedResponse, Fault> {
        let wanted: Wanted = ["name_display", "phone", "email"]
            .map(|f| (f.to_owned(), Shown::Masked))
            .into_iter()
            .collect();
        let opened = self.opened(tx, party).await?;
        let display = if opened.head.kind == PartyKind::Person {
            let names = self.names(tx, &opened, &wanted).await?;
            names.into_iter().find_map(|n| n.display)
        } else {
            let found = tx.optional::<ReadOrganisation>((row(party),)).await?;
            found
                .map(|o| unseal(&opened.contact, party, "organisation.legal_name", &o.0))
                .transpose()?
                .map(|name| personal(mask_words(&name)))
        };
        let contacts = self.contacts(tx, &opened, &wanted).await?;
        let of = |kind| {
            let found = contacts.iter().find(|c| c.r#type == kind);
            found.and_then(|c| c.value.clone())
        };
        let language = opened.head.language.as_deref();
        let language = language
            .map(|l| Language::parse(l).map_err(|_| Fault::Damaged("language")))
            .transpose()?;
        Ok(GetMaskedResponse {
            party: PartyMasked {
                party_id: party,
                kind: opened.head.kind,
                state: opened.head.state,
                level: opened.head.level,
                language,
                display_name: display,
                phone: of(PartyContactType::Phone),
                email: of(PartyContactType::Email),
            },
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
