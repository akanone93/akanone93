// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The contacts of a party: phone, email and address.

use kit_contract::UuidText;
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;

use crate::keys::KeyKind;
use crate::module::row;
use crate::queries::AddContact;
use crate::register::clear;
use crate::seal::seal;
use crate::{
    AddContactRequest, AddContactResponse, Fault, Parties, PartyContactState, PartyContactType,
    PartyError,
};

impl Parties {
    pub(crate) fn new_row(&self) -> RowId {
        let mut bytes = [0_u8; 16];
        self.random.fill(&mut bytes);
        let mut value = u128::from_be_bytes(bytes);
        // The version 4 and the variant of RFC 9562.
        value = (value & !(0xf << 76) & !(0x3 << 62)) | (0x4 << 76) | (0x2 << 62);
        RowId::new(value.to_be_bytes())
    }

    /// Records a contact. A verified number that another party holds is refused.
    ///
    /// # Errors
    /// `WLT-1301`, `WLT-1307` or `WLT-1302`.
    pub(crate) async fn add_contact_in(
        &self,
        tx: &mut Tx<'_>,
        request: &AddContactRequest,
    ) -> Result<AddContactResponse, Fault> {
        let (party, kind) = (request.party_id, request.r#type);
        let value = request.value.as_ref().map(clear);
        let (value, compared) = match kind {
            PartyContactType::Phone => {
                let phone = crate::normal::phone(value.ok_or(Fault::field("value"))?)?;
                (phone.to_owned(), Some(phone.to_owned()))
            }
            PartyContactType::Email => {
                let value = value.ok_or(Fault::field("value"))?;
                (value.to_owned(), Some(crate::normal::email(value)?))
            }
            PartyContactType::Address => (address(request)?, None),
        };
        let key_kind = match kind {
            PartyContactType::Address => KeyKind::Protected,
            _ => KeyKind::Contact,
        };
        let key = self.locked_key(tx, party, key_kind).await?;
        let sealed = seal(&key, party, "contact.value", &value)?;
        let hash = compared.map(|c| self.sealer.hash(&[kind.code(), &c]));
        let contact = self.new_row();
        let method = request.method.map(crate::PartyContactMethod::code);
        let kind_code = kind.code();
        let outcome = tx
            .optional::<AddContact>((
                contact,
                row(party),
                kind_code,
                &sealed,
                hash.as_deref(),
                method,
                request.primary,
            ))
            .await?;
        match outcome.as_ref().map(|(o,)| o.as_str()) {
            Some("done") => self.changed(tx, party, kind_code).await?,
            Some("taken") => {
                self.open_claim(tx, party, &value).await?;
                return Err(PartyError::NumberInUse.into());
            }
            Some("primary" | "state") => return Err(PartyError::StateNotAllowed.into()),
            _ => return Err(PartyError::PartyNotFound.into()),
        }
        let contact_id = UuidText::parse(&uuid(contact));
        Ok(AddContactResponse {
            contact_id: contact_id.map_err(|_| Fault::General(GeneralError::NotFound))?,
            state: if method.is_some() {
                PartyContactState::Verified
            } else {
                PartyContactState::Pending
            },
        })
    }
}

pub(crate) fn uuid(id: RowId) -> String {
    let mut text = String::new();
    for (at, byte) in id.as_bytes().iter().enumerate() {
        if matches!(at, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        for half in [byte >> 4, byte & 0x0f] {
            text.extend(char::from_digit(u32::from(half), 16));
        }
    }
    text
}

/// The parts of an address as one value; no fixed form.
fn address(request: &AddContactRequest) -> Result<String, Fault> {
    let parts = request.address.as_ref().map(|a| a.parts.as_slice());
    let parts = parts
        .filter(|p| !p.is_empty())
        .ok_or(Fault::field("address"))?;
    let mut lines = Vec::new();
    for part in parts {
        let value = crate::normal::text(clear(&part.value), "address")?;
        lines.push(format!("{}={value}", part.part.as_str()));
    }
    Ok(lines.join("\n"))
}
