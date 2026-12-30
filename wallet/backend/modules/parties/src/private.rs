// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Contacts of a phone, outside accounts and private texts (PTY-080 to PTY-083, PTY-100 to
//! PTY-107). Only the module that stored an entry reads it, except the outside account of an
//! instruction.

use std::collections::BTreeMap;

use kit_contract::{Country, EntityRef, Hash, Module, Principal};
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{OutsideAccountId, PartyId, PrivateTextId};

use crate::keys::{DataKey, KeyKind};
use crate::module::{party_of, row};
use crate::queries::{
    DeletePrivateRows, DropPrivate, LogReading, PutAccounts, PutNotes, ReadAccount, ReadNote,
};
use crate::reading::{address_of, code, personal};
use crate::register::clear;
use crate::registry::private;
use crate::seal::{seal, unseal};
use crate::{
    DeletePrivateRequest, DeletePrivateResponse, Fault, GetExternalAccountRequest,
    GetExternalAccountResponse, GetNoteRequest, GetNoteResponse, Parties, PartyError,
    PartyExternalAccount, PartyExternalAccountKind, PartyNoteKind, PartyStoredAccount,
    PartyTextLine, PutExternalAccountRequest, PutExternalAccountResponse, PutNoteRequest,
    PutNoteResponse,
};

/// The most entries of one call (PTY-105).
const MOST: usize = 500;

/// The columns of the outside accounts of one call.
#[derive(Default)]
struct Accounts {
    ids: Vec<RowId>,
    kinds: Vec<String>,
    names: Vec<Option<Vec<u8>>>,
    addresses: Vec<Option<Vec<u8>>>,
    places: Vec<String>,
    numbers: Vec<Option<Vec<u8>>>,
    details: Vec<Vec<u8>>,
    /// The masked display value and the keyed hash of each.
    told: Vec<(String, Option<Hash>)>,
}

/// The module that calls, when it may store or read with this purpose.
fn storing(caller: &Principal, purpose: &str, account: bool) -> Result<Module, Fault> {
    let module = caller.calling_module();
    let module = module.filter(|m| private(*m, purpose, account));
    module.ok_or_else(|| PartyError::FieldNotPermitted.into())
}

fn fits<T>(entries: &[T], field: &'static str) -> Result<(), Fault> {
    if entries.is_empty() || entries.len() > MOST {
        return Err(Fault::field(field));
    }
    Ok(())
}

/// The last four characters of a long number, else nothing.
fn display(number: Option<&str>) -> String {
    let long = number.filter(|n| n.chars().count() >= 8);
    let last: Vec<char> = long.map_or_else(Vec::new, |n| n.chars().rev().take(4).collect());
    let last: String = last.into_iter().rev().collect();
    format!("•••• {last}").trim_end().to_owned()
}

fn hex(bytes: &[u8]) -> Result<Hash, Fault> {
    let mut text = String::with_capacity(bytes.len().saturating_mul(2));
    for half in bytes.iter().flat_map(|b| [b >> 4, b & 0x0f]) {
        text.extend(char::from_digit(u32::from(half), 16));
    }
    Hash::parse(&text).map_err(|_| Fault::Damaged("hash"))
}

impl Parties {
    fn account(
        &self,
        owner: PartyId,
        key: &DataKey,
        given: &PartyExternalAccount,
        all: &mut Accounts,
    ) -> Result<(), Fault> {
        let text = |value: &str, field| crate::normal::text(value, field).map(str::to_owned);
        let name = given.name.as_ref().map(|n| text(clear(n), "name"));
        let name = name.transpose()?;
        let number = given.number.as_ref().map(|n| text(clear(n), "number"));
        let number = number.transpose()?;
        let mut address = Vec::new();
        for part in given.address.iter().flat_map(|a| &a.parts) {
            let value = text(clear(&part.value), "address")?;
            address.push(format!("{}={value}", part.part.as_str()));
        }
        let address = (!address.is_empty()).then(|| address.join("\n"));
        if name.is_none() && number.is_none() {
            return Err(Fault::field("number"));
        }
        let country = given.country.as_ref().map_or("", Country::as_str);
        let institution = given.institution_code.as_ref();
        let institution = institution.map_or("", kit_contract::Code::as_str);
        let compared = number.as_deref().map(crate::normal::number).transpose()?;
        let compared = compared.as_deref().unwrap_or("");
        let owner_text = owner.to_string();
        all.details.push(self.sealer.hash(&[
            "account",
            &owner_text,
            given.kind.code(),
            country,
            institution,
            compared,
            name.as_deref().unwrap_or(""),
            address.as_deref().unwrap_or(""),
        ]));
        let hash = number.is_some().then(|| {
            hex(&self
                .sealer
                .hash(&["external_number", institution, compared]))
        });
        all.told
            .push((display(number.as_deref()), hash.transpose()?));
        let sealed = |place: &str, value: Option<String>| {
            value.map(|v| seal(key, owner, place, &v)).transpose()
        };
        all.ids.push(RowId::new(
            OutsideAccountId::new(&*self.clock, &*self.random).to_bytes(),
        ));
        all.kinds.push(given.kind.code().to_owned());
        all.names.push(sealed("external_account.name", name)?);
        all.addresses
            .push(sealed("external_account.address", address)?);
        all.places.push(format!("{country} {institution}"));
        all.numbers.push(sealed("external_account.number", number)?);
        Ok(())
    }

    /// Stores outside accounts of an owner; the same details keep their ID.
    ///
    /// # Errors
    /// `WLT-1312` for another caller, `WLT-1301` for a value outside its format.
    pub(crate) async fn put_external_account_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &PutExternalAccountRequest,
    ) -> Result<PutExternalAccountResponse, Fault> {
        let module = storing(caller, request.purpose.as_str(), true)?;
        fits(&request.accounts, "accounts")?;
        let owner = self.survivor(tx, request.owner_id).await?;
        let key = self.locked_key(tx, owner, KeyKind::Contact).await?;
        let mut all = Accounts::default();
        for given in &request.accounts {
            self.account(owner, &key, given, &mut all)?;
        }
        let params = (
            row(owner),
            module.name(),
            &all.ids[..],
            &all.kinds[..],
            &all.names[..],
            &all.addresses[..],
            &all.places[..],
            &all.numbers[..],
            &all.details[..],
            request.purpose.as_str(),
        );
        let ids = tx.all::<PutAccounts>(params).await?;
        let mut stored = Vec::new();
        for ((id,), (shown, number_hash)) in ids.into_iter().zip(all.told) {
            let id = OutsideAccountId::from_bytes(*id.as_bytes());
            stored.push(PartyStoredAccount {
                external_account_id: id.map_err(|_| Fault::Damaged("account id"))?,
                display: personal(shown),
                number_hash,
            });
        }
        Ok(PutExternalAccountResponse { stored })
    }

    /// Raises an alert for a refused reading and passes the answer on.
    pub(crate) async fn watched<T>(
        &self,
        ctx: &mut Context,
        caller: &Principal,
        operation: &'static str,
        answer: Result<T, Fault>,
    ) -> Result<T, Fault> {
        if matches!(answer, Err(Fault::Refused(PartyError::FieldNotPermitted))) {
            self.alert(ctx, "field_not_permitted", &caller.name(), operation)
                .await?;
        }
        answer
    }

    pub(crate) async fn note_reading(
        tx: &mut Tx<'_>,
        owner: RowId,
        operation: &'static str,
        principal: &str,
        purpose: &str,
    ) -> Result<(), Fault> {
        let fields = ["private".to_owned()];
        let ids = [owner];
        let params = (
            &ids[..],
            operation,
            principal,
            Some(purpose),
            purpose,
            &fields[..],
        );
        tx.optional::<LogReading>(params).await?;
        Ok(())
    }

    /// Full details of an outside account, for its module or for the instruction.
    ///
    /// # Errors
    /// `WLT-1312` for another caller, `WLT-1320` when it is not stored.
    pub(crate) async fn get_external_account_in(
        &self,
        ctx: &mut Context,
        caller: &Principal,
        request: &GetExternalAccountRequest,
    ) -> Result<GetExternalAccountResponse, Fault> {
        let id = RowId::new(request.external_account_id.to_bytes());
        let purpose = request.purpose.as_str();
        let instruction = caller.calling_module() == Some(Module::Movement);
        let answer = async {
            let module = if instruction && purpose == "instruction" {
                None
            } else {
                Some(storing(caller, purpose, true)?)
            };
            let principal = caller.name();
            let boundary =
                Boundary::new("party.GetExternalAccountIn", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            ctx.transaction_boxed(Cause::operation("party.GetExternalAccount"), |tx| {
                let principal = &principal;
                Box::pin(async move {
                    let found = tx.optional::<ReadAccount>((id,)).await?;
                    let r = found.ok_or(PartyError::PrivateValueNotFound)?;
                    if module.is_some_and(|m| m.name() != r.0) {
                        return Err(PartyError::FieldNotPermitted.into());
                    }
                    let operation = "party.GetExternalAccount";
                    Self::note_reading(tx, r.1, operation, principal, purpose).await?;
                    let owner = party_of(r.1)?;
                    let wrapped = r.8.ok_or(PartyError::PrivateValueNotFound)?;
                    let key = self.sealer.open(owner, KeyKind::Contact, &wrapped).await?;
                    let open = |place: &str, value: Option<Vec<u8>>| {
                        value.map(|v| unseal(&key, owner, place, &v)).transpose()
                    };
                    let address = open("external_account.address", r.4)?;
                    let account = PartyExternalAccount {
                        kind: PartyExternalAccountKind::of(&r.2).ok_or(Fault::Damaged("kind"))?,
                        name: open("external_account.name", r.3)?.map(personal),
                        address: address.as_deref().map(address_of).transpose()?,
                        country: r
                            .5
                            .map(|c| Country::parse(&c).map_err(|_| Fault::Damaged("country")))
                            .transpose()?,
                        institution_code: r.6.as_deref().map(code).transpose()?,
                        number: open("external_account.number", r.7)?.map(personal),
                    };
                    Ok(GetExternalAccountResponse {
                        owner_id: owner,
                        account,
                    })
                })
            })
            .await
        }
        .await;
        self.watched(ctx, caller, "party.GetExternalAccount", answer)
            .await
    }

    /// Stores private texts of an owner.
    ///
    /// # Errors
    /// `WLT-1312` for another caller, `WLT-1301` for a text that is too long.
    pub(crate) async fn put_note_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &PutNoteRequest,
    ) -> Result<PutNoteResponse, Fault> {
        let module = storing(caller, request.purpose.as_str(), false)?;
        fits(&request.notes, "notes")?;
        let owner = self.survivor(tx, request.owner_id).await?;
        let key = self.locked_key(tx, owner, KeyKind::Contact).await?;
        let (mut ids, mut rows, mut kinds) = (Vec::new(), Vec::new(), Vec::new());
        let (mut texts, mut expires) = (Vec::new(), Vec::new());
        for note in &request.notes {
            let lines: Vec<&str> = note
                .lines
                .iter()
                .map(|l| l.text.as_ref().map_or("", clear))
                .collect();
            let control = lines.iter().any(|l| l.chars().any(char::is_control));
            let text = lines.join("\n");
            let long = text.chars().count() > usize::from(self.settings.text_max_length);
            if control || long || text.trim().is_empty() {
                return Err(Fault::field("text"));
            }
            if note.expires_at.is_some_and(|t| t <= self.clock.now()) {
                return Err(Fault::field("expires_at"));
            }
            let id = PrivateTextId::new(&*self.clock, &*self.random);
            ids.push(id);
            rows.push(RowId::new(id.to_bytes()));
            kinds.push(note.kind.code().to_owned());
            texts.push(seal(&key, owner, "note.text", &text)?);
            expires.push(note.expires_at.map_or_else(String::new, |t| t.to_string()));
        }
        let params = (
            row(owner),
            module.name(),
            request.purpose.as_str(),
            &rows[..],
            &kinds[..],
            &texts[..],
            &expires[..],
        );
        tx.optional::<PutNotes>(params).await?;
        Ok(PutNoteResponse { note_ids: ids })
    }

    /// A private text, for the module that stored it.
    ///
    /// # Errors
    /// `WLT-1312` for another caller, `WLT-1320` when it is not stored or has expired.
    pub(crate) async fn get_note_in(
        &self,
        ctx: &mut Context,
        caller: &Principal,
        request: &GetNoteRequest,
    ) -> Result<GetNoteResponse, Fault> {
        let id = RowId::new(request.note_id.to_bytes());
        let purpose = request.purpose.as_str();
        let now = self.clock.now().to_string();
        let answer = async {
            let module = storing(caller, purpose, false)?;
            let principal = caller.name();
            let boundary = Boundary::new("party.GetNoteIn", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            ctx.transaction_boxed(Cause::operation("party.GetNote"), |tx| {
                let (principal, now) = (&principal, &now);
                Box::pin(async move {
                    let found = tx.optional::<ReadNote>((id, &**now)).await?;
                    let r = found.ok_or(PartyError::PrivateValueNotFound)?;
                    if module.name() != r.0 {
                        return Err(PartyError::FieldNotPermitted.into());
                    }
                    Self::note_reading(tx, r.1, "party.GetNote", principal, purpose).await?;
                    let owner = party_of(r.1)?;
                    let wrapped = r.4.ok_or(PartyError::PrivateValueNotFound)?;
                    let key = self.sealer.open(owner, KeyKind::Contact, &wrapped).await?;
                    let text = unseal(&key, owner, "note.text", &r.3)?;
                    let line = |l: &str| PartyTextLine {
                        text: (!l.is_empty()).then(|| personal(l.to_owned())),
                    };
                    Ok(GetNoteResponse {
                        owner_id: owner,
                        kind: PartyNoteKind::of(&r.2).ok_or(Fault::Damaged("kind"))?,
                        lines: text.split('\n').map(line).collect(),
                    })
                })
            })
            .await
        }
        .await;
        self.watched(ctx, caller, "party.GetNote", answer).await
    }

    /// Deletes entries that the calling module stored.
    ///
    /// # Errors
    /// `WLT-1301` for another kind of ID or too many.
    pub(crate) async fn delete_private_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &DeletePrivateRequest,
    ) -> Result<DeletePrivateResponse, Fault> {
        let module = caller.calling_module();
        let module = module.ok_or(PartyError::FieldNotPermitted)?;
        fits(&request.entry_ids, "entry_ids")?;
        let (mut accounts, mut notes) = (Vec::new(), Vec::new());
        let mut given = BTreeMap::new();
        for entry in &request.entry_ids {
            let text = entry.as_str();
            let id = if let Ok(id) = OutsideAccountId::parse(text) {
                let id = RowId::new(id.to_bytes());
                accounts.push(id);
                id
            } else {
                let id = PrivateTextId::parse(text).map_err(|_| Fault::field("entry_ids"))?;
                let id = RowId::new(id.to_bytes());
                notes.push(id);
                id
            };
            given.insert(id, entry.clone());
        }
        let params = (module.name(), &accounts[..], &notes[..]);
        let deleted = tx.all::<DeletePrivateRows>(params).await?;
        let deleted_ids: Vec<EntityRef> = deleted
            .into_iter()
            .filter_map(|(id,)| given.get(&id).cloned())
            .collect();
        Ok(DeletePrivateResponse { deleted_ids })
    }

    /// Deletes texts whose time has come and the counters of past days.
    pub(crate) async fn drop_private(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        let now = self.clock.now().to_string();
        let today: String = now.chars().take(10).collect();
        tx.optional::<DropPrivate>((&now, &today)).await?;
        Ok(())
    }
}
