// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Changing fields (PTY-050, PTY-051, PTY-054). A verified field needs evidence and, from
//! staff, a second person; a customer never changes it. Every change keeps the old value.

use kit_contract::{Admitted, Approval, Caller, Code, Module, Principal};
use kit_db::Tx;
use kit_errors::GeneralError;
use kit_ids::PartyId;

use crate::keys::KeyKind;
use crate::module::row;
use crate::queries::{
    AddHistory, DetectDuplicates, PutName, PutOrganisation, ReadNames, ReadOrganisation,
    SetNameParts, UpdateParty,
};
use crate::reading::{Opened, own};
use crate::register::clear;
use crate::seal::{seal, unseal};
use crate::{
    Fault, Parties, PartyChanged, PartyError, PartyEvent, PartyKind, PartyLevel, PartyName,
    PartyState, UpdateRequest, UpdateResponse, op,
};

/// The columns of a name in the order of the table.
const PARTS: [&str; 6] = [
    "given",
    "fathers",
    "grandfathers",
    "family",
    "display",
    "preferred",
];

/// The stored name of one script, opened.
struct Name {
    script: String,
    parts: [Option<String>; 6],
    verified: bool,
    source: Option<String>,
    changed: bool,
}

/// The data of an organisation, opened.
struct Organisation {
    /// Legal name, trade name, registration number, registration date.
    texts: [Option<String>; 4],
    form: Option<String>,
    activity: Option<String>,
    verified: bool,
    source: Option<String>,
}

const ORGANISATION: [&str; 4] = [
    "legal_name",
    "trade_name",
    "registration_number",
    "registration_date",
];

/// The fields that change and their old values.
#[derive(Default)]
pub(crate) struct Changes {
    pub(crate) fields: Vec<String>,
    old: Vec<Option<String>>,
}

impl Changes {
    fn push(&mut self, field: &str, old: Option<String>) {
        self.fields.push(field.to_owned());
        self.old.push(old);
    }
}

/// What is stored now.
struct Current {
    names: Vec<Name>,
    organisation: Option<Organisation>,
}

impl Current {
    fn verified(&self) -> bool {
        self.names.iter().any(|n| n.verified)
            || self.organisation.as_ref().is_some_and(|o| o.verified)
    }
}

fn not_allowed() -> Fault {
    Fault::General(GeneralError::NotAllowed)
}

/// Whether the request touches what is verified, or says that something is.
fn touches_verified(request: &UpdateRequest, level: PartyLevel, current: &Current) -> bool {
    let identity = current.verified() || level != PartyLevel::Level0;
    let dated = request.date_of_birth.is_some() || request.gender.is_some();
    let names = !request.names.is_empty();
    let organisation = request.organisation.as_ref();
    (identity && dated)
        || (names && current.names.iter().any(|n| n.verified))
        || (organisation.is_some() && current.organisation.as_ref().is_some_and(|o| o.verified))
        || request.names.iter().any(|n| n.verified)
        || organisation.is_some_and(|o| o.verified)
}

/// Who may change what: the word of the source in the history, or the refusal.
fn allowed(
    admitted: &Admitted<op::Update>,
    request: &UpdateRequest,
    verified: bool,
) -> Result<&'static str, Fault> {
    let caller = admitted.principal();
    let proven = !request.evidence.is_empty();
    let source = match caller.caller() {
        Caller::Customer => {
            if verified {
                return Err(PartyError::VerifiedFieldLocked.into());
            }
            let claims = request.names.iter().any(|n| n.source.is_some());
            if request.segment.is_some() || request.organisation.is_some() || claims {
                return Err(not_allowed());
            }
            return Ok("customer");
        }
        Caller::Staff => {
            if verified {
                let two = [Approval::FourEyes, Approval::Reason];
                admitted.demand(&two).map_err(Fault::General)?;
            }
            "staff"
        }
        Caller::System if caller.calling_module() == Some(Module::Onboarding) => "register",
        _ => return Err(PartyError::CallerNotAllowed.into()),
    };
    if verified && !proven {
        return Err(PartyError::ProofMissing.into());
    }
    Ok(source)
}

fn may_call(caller: &Principal, party: PartyId) -> Result<(), Fault> {
    if caller.caller() == Caller::Customer && !own(caller, party) {
        return Err(PartyError::PartyNotFound.into());
    }
    Ok(())
}

fn version(etag: Option<&Code>) -> Result<Option<i64>, Fault> {
    etag.map(|e| {
        let number = e.as_str().strip_prefix('v').and_then(|n| n.parse().ok());
        number.ok_or(Fault::field("etag"))
    })
    .transpose()
}

impl Parties {
    async fn current(&self, tx: &mut Tx<'_>, opened: &Opened) -> Result<Current, Fault> {
        let party = opened.party;
        let open = |place: &str, value: Option<Vec<u8>>, key: KeyKind| {
            let key = match key {
                KeyKind::Contact => &opened.contact,
                KeyKind::Protected => &opened.protected,
            };
            value.map(|v| unseal(key, party, place, &v)).transpose()
        };
        let mut names = Vec::new();
        for r in tx.all::<ReadNames>((row(party),)).await? {
            let mut columns: [Option<String>; 6] = Default::default();
            let sealed = [r.1, r.2, r.3, r.4, r.5, r.6];
            for ((column, value), place) in columns.iter_mut().zip(sealed).zip(PARTS) {
                *column = open(&format!("name.{place}"), value, KeyKind::Contact)?;
            }
            names.push(Name {
                script: r.0,
                parts: columns,
                verified: r.7,
                source: r.8,
                changed: false,
            });
        }
        let organisation = match tx.optional::<ReadOrganisation>((row(party),)).await? {
            None => None,
            Some(r) => Some(Organisation {
                texts: [
                    open("organisation.legal_name", Some(r.0), KeyKind::Contact)?,
                    open("organisation.trade_name", r.1, KeyKind::Contact)?,
                    open("organisation.registration_number", r.2, KeyKind::Protected)?,
                    open("organisation.registration_date", r.4, KeyKind::Protected)?,
                ],
                form: r.3,
                activity: r.5,
                verified: r.6,
                source: r.7,
            }),
        };
        Ok(Current {
            names,
            organisation,
        })
    }

    /// Changes fields of a party.
    ///
    /// # Errors
    /// `WLT-1314` for a customer and a verified field, `WLT-0012` for staff without a second
    /// person, `WLT-0008` for an old version.
    pub(crate) async fn update_in(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::Update>,
        request: &UpdateRequest,
    ) -> Result<UpdateResponse, Fault> {
        let caller = admitted.principal();
        let party = self.survivor(tx, request.party_id).await?;
        may_call(caller, party)?;
        self.locked_key(tx, party, KeyKind::Protected).await?;
        let opened = self.opened(tx, party).await?;
        let state = opened.head.state;
        if !matches!(
            state,
            PartyState::Prospect | PartyState::Active | PartyState::Restricted
        ) {
            return Err(PartyError::StateNotAllowed.into());
        }
        let mut current = self.current(tx, &opened).await?;
        let verified = touches_verified(request, opened.head.level, &current);
        let source = allowed(admitted, request, verified)?;
        let mut changes = Changes::default();
        // The names and the organisation are checked and written before the party, and the
        // version of the party is checked last: a refusal here rolls nothing back.
        let version = version(request.etag.as_ref())?;
        if request.organisation.is_some() && opened.head.kind == PartyKind::Person {
            return Err(Fault::field("organisation"));
        }
        if !request.names.is_empty() && opened.head.kind != PartyKind::Person {
            return Err(Fault::field("names"));
        }
        let etag = self
            .change_party(tx, &opened, request, version, &mut changes)
            .await?;
        self.change_names(tx, &opened, request, &mut current, &mut changes)
            .await?;
        self.change_organisation(tx, &opened, request, &mut current, &mut changes)
            .await?;
        if let Some(birth) = &request.date_of_birth {
            self.move_guardian_end(tx, party, clear(birth)).await?;
        }
        if !changes.fields.is_empty() {
            let actor = caller.name();
            self.keep_old(tx, &opened, &changes, source, &actor, &request.evidence)
                .await?;
            self.tell_changed(tx, party, &changes.fields).await?;
            tx.optional::<DetectDuplicates>((row(party),)).await?;
        }
        Ok(UpdateResponse {
            party_id: party,
            changed_fields: changes
                .fields
                .iter()
                .map(|f| crate::reading::code(f))
                .collect::<Result<_, _>>()?,
            etag: crate::reading::code(&format!("v{etag}"))?,
        })
    }

    pub(crate) async fn tell_changed(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        fields: &[String],
    ) -> Result<(), Fault> {
        let fields = fields.iter().map(|f| crate::reading::code(f));
        let event = PartyChanged {
            party_id: party,
            fields: fields.collect::<Result<_, _>>()?,
        };
        self.tell(tx, party, PartyEvent::Changed(event)).await
    }

    async fn change_party(
        &self,
        tx: &mut Tx<'_>,
        opened: &Opened,
        request: &UpdateRequest,
        version: Option<i64>,
        changes: &mut Changes,
    ) -> Result<i64, Fault> {
        let (party, head, key) = (opened.party, &opened.head, &opened.protected);
        let was = |place: &str, value: &Option<Vec<u8>>| {
            let value = value.as_deref();
            value.map(|v| unseal(key, party, place, v)).transpose()
        };
        let mut note = |field: &str, given: bool, old: Option<String>| {
            if given {
                changes.push(field, old);
            }
        };
        let country = request.residence_country.as_ref().map(clear);
        country
            .map(|c| crate::normal::country(c, "residence_country"))
            .transpose()?;
        let today: String = self.clock.now().to_string().chars().take(10).collect();
        let birth = request.date_of_birth.as_ref();
        let birth = birth
            .map(|d| crate::normal::birth_date(clear(d), &today))
            .transpose()?;
        let tax: Vec<&str> = request.tax_residence.iter().map(clear).collect();
        for code in &tax {
            crate::normal::country(code, "tax_residence")?;
        }
        let tax = (!tax.is_empty()).then(|| tax.join(" "));
        let number = request.tax_number.as_ref().map(clear);
        number
            .map(|n| crate::normal::text(n, "tax_number"))
            .transpose()?;
        let language = request
            .language
            .as_ref()
            .map(kit_contract::Language::as_str);
        let segment = request.segment.as_ref().map(Code::as_str);
        let gender = request.gender.as_ref().map(Code::as_str);
        note(
            "language",
            language.is_some(),
            head.language().map(str::to_owned),
        );
        let optional = |place: &str, value: Option<&str>| {
            value.map(|v| seal(key, party, place, v)).transpose()
        };
        let residence = optional("party.residence", country)?;
        let dob = optional("party.dob", birth.as_deref())?;
        let sealed_gender = optional("party.gender", gender)?;
        let tax = optional("party.tax_residence", tax.as_deref())?;
        let number = optional("party.tax_number", number)?;
        let hash = birth.as_deref().map(|d| self.sealer.hash(&["birth", d]));
        note("segment", segment.is_some(), None);
        note(
            "residence_country",
            residence.is_some(),
            was("party.residence", &head.residence)?,
        );
        note("date_of_birth", dob.is_some(), was("party.dob", &head.dob)?);
        note("gender", gender.is_some(), None);
        note("tax_residence", tax.is_some(), None);
        note("tax_number", number.is_some(), None);
        note("findable", request.findable.is_some(), None);
        let params = (
            row(party),
            version,
            language,
            segment,
            residence.as_deref(),
            dob.as_deref(),
            birth.as_ref().map(|_| "day"),
            hash.as_deref(),
            sealed_gender.as_deref(),
            tax.as_deref(),
            number.as_deref(),
            request.findable,
        );
        let found = tx.optional::<UpdateParty>(params).await?;
        let etag = found.and_then(|(e,)| e).and_then(|e| e.parse().ok());
        etag.ok_or(Fault::General(GeneralError::ChangedMeanwhile))
    }

    async fn change_names(
        &self,
        tx: &mut Tx<'_>,
        opened: &Opened,
        request: &UpdateRequest,
        current: &mut Current,
        changes: &mut Changes,
    ) -> Result<(), Fault> {
        let preferred = request.preferred_name.as_ref().map(clear);
        if request.names.is_empty() && preferred.is_none() {
            return Ok(());
        }
        let old_names = shown(&current.names, 4);
        let old_preferred = shown(&current.names, 5);
        for given in &request.names {
            merge_name(&mut current.names, given)?;
        }
        if let Some(preferred) = preferred {
            crate::normal::text(preferred, "preferred")?;
            for name in &mut current.names {
                name.parts[5] = Some(preferred.to_owned());
                name.changed = true;
            }
            changes.push("preferred_name", old_preferred);
        }
        for name in current.names.iter().filter(|n| n.changed) {
            self.write_name(tx, opened, name).await?;
        }
        if !request.names.is_empty() {
            changes.push("names", old_names);
            let mut hashes = Vec::new();
            for name in &current.names {
                for part in name.parts.iter().take(4).flatten() {
                    let words = crate::normal::name_parts(part);
                    hashes.extend(words.iter().map(|w| self.sealer.hash(&["name", w])));
                }
            }
            tx.optional::<SetNameParts>((row(opened.party), &hashes))
                .await?;
        }
        Ok(())
    }

    async fn write_name(&self, tx: &mut Tx<'_>, opened: &Opened, name: &Name) -> Result<(), Fault> {
        let mut sealed: [Option<Vec<u8>>; 6] = Default::default();
        for ((out, part), place) in sealed.iter_mut().zip(&name.parts).zip(PARTS) {
            let place = format!("name.{place}");
            *out = part
                .as_deref()
                .map(|v| seal(&opened.contact, opened.party, &place, v))
                .transpose()?;
        }
        let [given, fathers, grandfathers, family, display, preferred] = &sealed;
        tx.optional::<PutName>((
            row(opened.party),
            &name.script,
            given.as_deref(),
            fathers.as_deref(),
            grandfathers.as_deref(),
            family.as_deref(),
            display.as_deref(),
            preferred.as_deref(),
            name.verified,
            name.source.as_deref(),
        ))
        .await?;
        Ok(())
    }

    async fn change_organisation(
        &self,
        tx: &mut Tx<'_>,
        opened: &Opened,
        request: &UpdateRequest,
        current: &mut Current,
        changes: &mut Changes,
    ) -> Result<(), Fault> {
        let (Some(given), Some(stored)) = (&request.organisation, &mut current.organisation) else {
            return Ok(());
        };
        let new = [
            Some(clear(&given.legal_name)),
            given.trade_name.as_ref().map(clear),
            given.registration_number.as_ref().map(clear),
            given.registration_date.as_ref().map(clear),
        ];
        for ((old, new), field) in stored.texts.iter_mut().zip(new).zip(ORGANISATION) {
            if let Some(new) = new {
                crate::normal::text(new, field)?;
                changes.push(field, old.replace(new.to_owned()));
            }
        }
        let code = |c: &Option<Code>| c.as_ref().map(|c| c.as_str().to_owned());
        stored.form = code(&given.legal_form).or(stored.form.take());
        stored.activity = code(&given.activity_code).or(stored.activity.take());
        stored.source = code(&given.source).or(stored.source.take());
        stored.verified = given.verified;
        let mut sealed: [Option<Vec<u8>>; 4] = Default::default();
        let keys = [
            &opened.contact,
            &opened.contact,
            &opened.protected,
            &opened.protected,
        ];
        let each = sealed
            .iter_mut()
            .zip(&stored.texts)
            .zip(ORGANISATION.iter().zip(keys));
        for ((out, text), (field, key)) in each {
            let place = format!("organisation.{field}");
            *out = text
                .as_deref()
                .map(|v| seal(key, opened.party, &place, v))
                .transpose()?;
        }
        let [legal, trade, number, date] = &sealed;
        let hash = stored.texts[2..3].iter().flatten().next();
        let hash = hash.map(|n| crate::normal::number(n)).transpose()?;
        let hash = hash.map(|n| self.sealer.hash(&["registration", &n]));
        tx.optional::<PutOrganisation>((
            row(opened.party),
            legal.as_deref().ok_or(Fault::field("legal_name"))?,
            trade.as_deref(),
            number.as_deref(),
            hash.as_deref(),
            stored.form.as_deref(),
            date.as_deref(),
            stored.activity.as_deref(),
            stored.verified,
            stored.source.as_deref(),
        ))
        .await?;
        Ok(())
    }

    /// The history of a change: old values and evidence, sealed.
    async fn keep_old(
        &self,
        tx: &mut Tx<'_>,
        opened: &Opened,
        changes: &Changes,
        source: &str,
        actor: &str,
        evidence: &[kit_contract::PersonalText],
    ) -> Result<(), Fault> {
        let (party, key) = (opened.party, &opened.protected);
        let old = changes.fields.iter().zip(&changes.old).map(|(field, old)| {
            let place = format!("history.{field}");
            old.as_deref()
                .map(|v| seal(key, party, &place, v))
                .transpose()
        });
        let old: Vec<Option<Vec<u8>>> = old.collect::<Result<_, Fault>>()?;
        let evidence: Vec<&str> = evidence.iter().map(clear).collect();
        let evidence = (!evidence.is_empty())
            .then(|| seal(key, party, "history.evidence", &evidence.join("\n")))
            .transpose()?;
        tx.optional::<AddHistory>((
            row(party),
            &changes.fields,
            &old,
            source,
            actor,
            evidence.as_deref(),
        ))
        .await?;
        Ok(())
    }
}

/// One column of every script, as one text.
fn shown(names: &[Name], column: usize) -> Option<String> {
    let all: Vec<&str> = names
        .iter()
        .filter_map(|n| n.parts.get(column).and_then(Option::as_deref))
        .collect();
    (!all.is_empty()).then(|| all.join(" "))
}

/// The given name replaces the name of its script.
fn merge_name(names: &mut Vec<Name>, given: &PartyName) -> Result<(), Fault> {
    if given.given.is_none() {
        return Err(Fault::field("given"));
    }
    let values = [
        &given.given,
        &given.fathers,
        &given.grandfathers,
        &given.family,
    ]
    .map(|v| v.as_ref().map(clear));
    for value in values.into_iter().flatten() {
        crate::normal::text(value, "names")?;
    }
    let script = given.script.code();
    let kept = names.iter().position(|n| n.script == script);
    let preferred = given.preferred.as_ref().map(clear).map(str::to_owned);
    let kept = kept.map(|at| names.remove(at));
    let preferred = preferred.or_else(|| kept.and_then(|n| n.parts[5].clone()));
    let [first, second, third, family] = values.map(|v| v.map(str::to_owned));
    let display = values.into_iter().flatten().collect::<Vec<_>>().join(" ");
    names.push(Name {
        script: script.to_owned(),
        parts: [first, second, third, family, Some(display), preferred],
        verified: given.verified,
        source: given.source.as_ref().map(|s| s.as_str().to_owned()),
        changed: true,
    });
    Ok(())
}
