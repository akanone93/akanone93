// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database says of a group, turned into the answers of the interface. The database
//! writes the words of the interface and plain UUIDs; here the UUIDs get their kind.

use kit_contract::Wire;
use kit_db::Tx;
use kit_ids::{PartyId, PrivateTextId, SavingsGroupId, WalletId};
use serde_json::{Value, json};

use crate::common::{id, rid};
use crate::fault::{Fault, NOT_FOUND};
use crate::ports::Outside;
use crate::queries::{GroupViewTx, VoteViewTx};
use crate::{SavingsError, SavingsGroup, SavingsModule};

/// The refusal of a word that a function of the database answers.
pub(crate) fn outcome(word: &str) -> Result<(), Fault> {
    let own = match word {
        "OK" => return Ok(()),
        "NOT_FOUND" => return Err(NOT_FOUND),
        "APPROVAL" => return Err(kit_errors::GeneralError::ApprovalRequired.into()),
        "KEY_REUSED" => return Err(kit_errors::GeneralError::KeyReused.into()),
        "NOT_ALLOWED" => SavingsError::NotGroupAllowed,
        "STATE" => SavingsError::GroupState,
        "RUNNING" => SavingsError::GroupPayoutRunning,
        "RULES" => SavingsError::GroupRulesInvalid,
        "FUNDS" => SavingsError::GroupFunds,
        "FROZEN" => SavingsError::GroupFrozen,
        "LIMIT" => SavingsError::GroupLimit,
        _ => return Err(Fault::Damaged),
    };
    Err(own.into())
}

/// Gives the plain UUIDs of an object the text of their kind.
pub(crate) fn named(value: &mut Value) -> Result<(), Fault> {
    let Some(map) = value.as_object_mut() else {
        return Ok(());
    };
    for (key, field) in map.iter_mut() {
        let Some(text) = field.as_str() else { continue };
        let written = match key.as_str() {
            "walletId" => id!(WalletId, text)?.to_string(),
            "nameRef" | "reasonRef" | "answersRef" => id!(PrivateTextId, text)?.to_string(),
            "partyId" | "receiverPartyId" | "holderPartyId" | "insuredPartyId" => {
                id!(PartyId, text)?.to_string()
            }
            "groupId" => id!(SavingsGroupId, text)?.to_string(),
            "movementId" => id!(kit_ids::MovementId, text)?.to_string(),
            _ => continue,
        };
        *field = Value::String(written);
    }
    Ok(())
}

pub(crate) fn parsed(text: &str) -> Result<Value, Fault> {
    serde_json::from_str(text).map_err(|_| Fault::Damaged)
}

pub(crate) fn accepted<A: Wire>(value: Value) -> Result<A, Fault> {
    A::accept(value).map_err(|_| Fault::Damaged)
}

pub(crate) fn money_json(currency: &str, units: i64) -> Value {
    json!({"currencyCode": currency, "minorUnits": units.to_string()})
}

/// The group, locked rows are read as this transaction sees them.
pub(crate) async fn view_in(tx: &mut Tx<'_>, group: SavingsGroupId) -> Result<String, Fault> {
    let found = tx.optional::<GroupViewTx>((rid!(group),)).await?;
    Ok(found.ok_or(NOT_FOUND)?.0)
}

pub(crate) async fn vote_in(tx: &mut Tx<'_>, vote: kit_db::RowId) -> Result<Value, Fault> {
    let found = tx.optional::<VoteViewTx>((vote,)).await?;
    let mut value = parsed(&found.ok_or(NOT_FOUND)?.0)?;
    named(&mut value)?;
    Ok(value)
}

/// Whether this person is a member now. Who has declined, left, was expelled or has died sees
/// the group no more.
pub(crate) fn belongs(view: &str, party: PartyId) -> Result<bool, Fault> {
    let value = parsed(view)?;
    let members = value
        .get("members")
        .and_then(Value::as_array)
        .ok_or(Fault::Damaged)?;
    for member in members {
        let text = member
            .get("partyId")
            .and_then(Value::as_str)
            .ok_or(Fault::Damaged)?;
        let state = member.get("state").and_then(Value::as_str);
        let state = state.ok_or(Fault::Damaged)?;
        let present = ["_INVITED", "_ACCEPTED", "_ACTIVE", "_LEAVING"];
        if id!(PartyId, text)? == party && present.iter().any(|end| state.ends_with(end)) {
            return Ok(true);
        }
    }
    Ok(false)
}

impl<O: Outside> SavingsModule<O> {
    /// A person who is restricted or closed takes no part (`SAV-057`).
    pub(crate) async fn standing(&self, party: PartyId) -> Result<(), Fault> {
        if self.outside.may_take_part(party).await? {
            Ok(())
        } else {
            Err(SavingsError::NotGroupAllowed.into())
        }
    }

    /// A text of somebody else is as if it did not exist.
    pub(crate) async fn own_text(&self, party: PartyId, text: PrivateTextId) -> Result<(), Fault> {
        if self.outside.owns_text(party, text).await? {
            Ok(())
        } else {
            Err(NOT_FOUND)
        }
    }

    /// The group as an answer: with the balance of its wallet and masked names (`SAV-044`).
    pub(crate) async fn shown_group(&self, view: &str) -> Result<SavingsGroup, Fault> {
        let mut value = parsed(view)?;
        named(&mut value)?;
        let object = value.as_object_mut().ok_or(Fault::Damaged)?;
        let id = object
            .get("id")
            .and_then(Value::as_str)
            .ok_or(Fault::Damaged)?;
        let id = id!(SavingsGroupId, id)?.to_string();
        object.insert("id".to_owned(), id.into());
        let currency = object.remove("currency").ok_or(Fault::Damaged)?;
        let currency = currency.as_str().ok_or(Fault::Damaged)?;
        let balance = match object.get("walletId").and_then(Value::as_str) {
            Some(wallet) => {
                let wallet = WalletId::parse(wallet).map_err(|_| Fault::Damaged)?;
                self.facts(wallet).await?.booked.minor_units()
            }
            None => 0,
        };
        object.insert("balance".to_owned(), money_json(currency, balance));
        let protection = self.protection("group")?.write();
        object.insert("protection".to_owned(), protection);
        let members = object.get_mut("members").and_then(Value::as_array_mut);
        let members = members.ok_or(Fault::Damaged)?;
        let mut parties = Vec::new();
        for member in members.iter_mut() {
            named(member)?;
            let text = member
                .get("partyId")
                .and_then(Value::as_str)
                .ok_or(Fault::Damaged)?;
            parties.push(PartyId::parse(text).map_err(|_| Fault::Damaged)?);
        }
        let names = self.outside.masked_names(&parties).await?;
        for (member, name) in members.iter_mut().zip(names) {
            if let (Some(member), Some(name)) = (member.as_object_mut(), name) {
                member.insert("name".to_owned(), name.to_string().into());
            }
        }
        accepted(value)
    }
}
