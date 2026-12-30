// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The parts of the data of a party that have rows of their own, and the masked view.

use crate::reading::{
    Opened, Wanted, address_of, code, codes, mask_email, mask_phone, mask_words, own, personal,
};
use kit_contract::{Caller, Language, Principal, UuidText};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartyId};

use crate::contacts::uuid;
use crate::keys::DataKey;
use crate::module::row;
use crate::queries::{LogReading, ReadContacts, ReadNames, ReadNumbers, ReadOrganisation};
use crate::registry::Shown;
use crate::seal::unseal;
use crate::{
    Fault, GetMaskedRequest, GetMaskedResponse, Parties, PartyContact, PartyContactMethod,
    PartyContactState, PartyContactType, PartyError, PartyIdentityNumber, PartyKind, PartyMasked,
    PartyName, PartyNameScript, PartyOrganisation,
};

impl Parties {
    /// All name parts, or only the display name, masked when the registry says so. A caller
    /// of payments gets the payment name of the pack (PTY-108).
    pub(crate) async fn names(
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
    pub(crate) async fn contacts(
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

    pub(crate) async fn numbers(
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

    pub(crate) async fn organisation(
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
        let boundary = Boundary::new("party.GetMaskedIn", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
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
        let language = opened.head.language();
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
