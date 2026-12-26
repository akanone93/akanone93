// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stored movement, read in the transaction that works on it.

use core::fmt::Write as _;
use std::collections::BTreeMap;

use kit_contract::{EntityRef, Hash};
use kit_db::{RowId, Tx};
use kit_ids::{
    ApprovalId, DeviceId, HoldId, Instant, MandateId, MovementId, MovementReference, PartyId,
    PrivateTextId, QuoteId, WalletId,
};
use kit_money::{Currency, Money};

use crate::engine::{Fault, row};
use crate::queries::{Find, FindMore, Uses};
use crate::quote::code;
use crate::{
    Movement, MovementCharge, MovementEndpoint, MovementEndpointKind, MovementInitiator,
    MovementInitiatorKind, MovementOutcome, MovementPayer, MovementProofClass, MovementState,
};

/// A movement as the database holds it.
pub(crate) struct Stored {
    pub(crate) movement: Movement,
    pub(crate) party: PartyId,
    pub(crate) source: WalletId,
    pub(crate) destination: WalletId,
    pub(crate) destination_party: PartyId,
    pub(crate) fee: Money,
    pub(crate) tax: Money,
    /// What is due of each tax, by its name.
    pub(crate) taxes: BTreeMap<String, i64>,
    pub(crate) approval_hash: [u8; 32],
    pub(crate) created_ms: i64,
}

fn instant(ms: i64) -> Result<Instant, Fault> {
    Instant::from_unix_millis(ms).map_err(|_| Fault::Damaged("instant"))
}

fn wallet(id: RowId) -> Result<WalletId, Fault> {
    WalletId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("wallet"))
}

fn endpoint(id: WalletId) -> Result<MovementEndpoint, Fault> {
    let reference = EntityRef::parse(&id.to_string()).map_err(|_| Fault::Damaged("endpoint"))?;
    Ok(MovementEndpoint {
        kind: MovementEndpointKind::Wallet,
        reference: Some(reference),
        account_id: None,
        account_code: None,
    })
}

fn party(text: &str) -> Result<PartyId, Fault> {
    PartyId::parse(text).map_err(|_| Fault::Damaged("party"))
}

fn hex(hash: [u8; 32]) -> String {
    hash.iter().fold(String::new(), |mut text, byte| {
        // Writing into a String does not fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn id_of<T, E>(id: RowId, make: fn([u8; 16]) -> Result<T, E>) -> Result<T, Fault> {
    make(*id.as_bytes()).map_err(|_| Fault::Damaged("id"))
}

pub(crate) fn hash_of(bytes: [u8; 32]) -> Result<Hash, Fault> {
    Hash::parse(&hex(bytes)).map_err(|_| Fault::Damaged("hash"))
}

fn initiator(owner: PartyId, device: &str) -> Result<MovementInitiator, Fault> {
    // A movement of a mandate keeps the name of the module where a phone would stand.
    if !device.starts_with("dev_") {
        return Ok(MovementInitiator {
            kind: MovementInitiatorKind::System,
            party_id: Some(owner),
            role: None,
            acting_for: None,
            staff_id: None,
            module: Some(code(device)?),
            device_id: None,
            channel: code("system")?,
        });
    }
    Ok(MovementInitiator {
        kind: MovementInitiatorKind::Person,
        party_id: Some(owner),
        role: Some(code("customer")?),
        acting_for: None,
        staff_id: None,
        module: None,
        device_id: Some(DeviceId::parse(device).map_err(|_| Fault::Damaged("device"))?),
        channel: code("app")?,
    })
}

/// Stands before the name of a tax in the stored codes of the charges.
pub(crate) const TAX_MARK: &str = "tax:";

/// The stored charges that are taxes, added up for each name.
fn taxes(codes: &[String], amounts: &[i64]) -> Result<BTreeMap<String, i64>, Fault> {
    let mut found = BTreeMap::new();
    for (code, units) in codes.iter().zip(amounts) {
        if let Some(name) = code.strip_prefix(TAX_MARK) {
            let sum: &mut i64 = found.entry(name.to_owned()).or_default();
            *sum = sum.checked_add(*units).ok_or(Fault::Damaged("tax"))?;
        }
    }
    Ok(found)
}

/// The charge lines of a quote or a movement, from their stored columns.
pub(crate) fn charges(
    codes: &[String],
    amounts: &[i64],
    payers: &[String],
    currency: kit_money::Currency,
) -> Result<Vec<MovementCharge>, Fault> {
    codes
        .iter()
        .zip(amounts)
        .zip(payers)
        .map(|((charge, units), who)| {
            Ok(MovementCharge {
                code: code(charge.strip_prefix(TAX_MARK).unwrap_or(charge))?,
                amount: Money::new(currency, *units),
                payer: match who.as_str() {
                    "source" => MovementPayer::Source,
                    "receiver" => MovementPayer::Receiver,
                    _ => return Err(Fault::Damaged("payer")),
                },
            })
        })
        .collect()
}

/// Reads a movement; nothing if there is none.
pub(crate) async fn load(tx: &mut Tx<'_>, id: MovementId) -> Result<Option<Stored>, Fault> {
    Ok(load_many(tx, &[row(id.to_bytes())]).await?.pop())
}

/// Reads these movements with two statements, in the order of their IDs.
pub(crate) async fn load_many(tx: &mut Tx<'_>, ids: &[RowId]) -> Result<Vec<Stored>, Fault> {
    let found = tx.all::<Find>((ids,)).await?;
    let more = tx.all::<FindMore>((ids,)).await?;
    if found.len() != more.len() {
        return Err(Fault::Damaged("movement"));
    }
    let uses = tx.all::<Uses>((ids,)).await?;
    let both = found.iter().zip(&more);
    both.map(|(found, more)| {
        let id = id_of(more.11, MovementId::from_bytes)?;
        let mut stored = assemble(id, found, more)?;
        if let Some((_, mandate, execution, hash)) = uses.iter().find(|used| used.0 == more.11) {
            let movement = &mut stored.movement;
            movement.proof_class = MovementProofClass::Mandate;
            movement.proof_hash = Some(hash_of(*hash.as_bytes())?);
            movement.mandate_id = Some(id_of(*mandate, MandateId::from_bytes)?);
            movement.execution =
                Some(u32::try_from(*execution).map_err(|_| Fault::Damaged("execution"))?);
        }
        Ok(stored)
    })
    .collect()
}

type Found = <Find as kit_db::Query>::Row;
type More = <FindMore as kit_db::Query>::Row;

/// The wallets and persons of a stored movement.
struct Ends {
    owner: PartyId,
    source: WalletId,
    destination: WalletId,
}

fn assemble(id: MovementId, found: &Found, more: &More) -> Result<Stored, Fault> {
    let currency = Currency::parse(&found.10).map_err(|_| Fault::Damaged("currency"))?;
    let ends = Ends {
        owner: party(&found.5)?,
        source: wallet(found.7)?,
        destination: wallet(found.8)?,
    };
    let (fee, tax) = (found.14, found.15);
    let approval_hash = *more.5.as_bytes();
    let created_ms = more.8;
    let destination_party = party(&found.9)?;
    Ok(Stored {
        movement: movement_of(id, &ends, currency, found, more)?,
        party: ends.owner,
        source: ends.source,
        destination: ends.destination,
        destination_party,
        fee: Money::new(currency, fee),
        tax: Money::new(currency, tax),
        taxes: taxes(&more.0, &more.1)?,
        approval_hash,
        created_ms,
    })
}

fn movement_of(
    id: MovementId,
    ends: &Ends,
    currency: Currency,
    found: &Found,
    more: &More,
) -> Result<Movement, Fault> {
    let (reference, kind, version, state, reason, _, device, ..) = found;
    let (.., amount, received, total, _, _) = *found;
    let (codes, amounts, payers, quote, approval, hash, hold, note, created_ms, final_ms, ..) =
        more;
    let (quote, approval, hold, note) = (*quote, *approval, *hold, *note);
    let (created_ms, final_ms) = (*created_ms, *final_ms);
    let money = |units| Money::new(currency, units);
    Ok(Movement {
        movement_id: id,
        reference: MovementReference::parse(reference).map_err(|_| Fault::Damaged("reference"))?,
        movement_type: code(kind)?,
        definition_version: u32::try_from(*version).map_err(|_| Fault::Damaged("version"))?,
        state: MovementState::of(state).ok_or(Fault::Damaged("state"))?,
        reason: reason.as_deref().map(code).transpose()?,
        outcome: MovementOutcome::Known,
        initiator: initiator(ends.owner, device)?,
        source: endpoint(ends.source)?,
        destination: endpoint(ends.destination)?,
        amount: money(amount),
        received: money(received),
        total: Some(money(total)),
        charges: charges(codes, amounts, payers, currency)?,
        rate: None,
        quote_id: Some(id_of(quote, QuoteId::from_bytes)?),
        approval_id: Some(id_of(approval, ApprovalId::from_bytes)?),
        hold_id: hold.map(|id| id_of(id, HoldId::from_bytes)).transpose()?,
        proof_class: MovementProofClass::Person,
        proof_hash: Some(hash_of(*hash.as_bytes())?),
        mandate_id: None,
        execution: None,
        route: None,
        network_ref: None,
        parent_id: None,
        relation: None,
        structured_reference: None,
        note_ref: note
            .map(|id| id_of(id, PrivateTextId::from_bytes))
            .transpose()?,
        created_at: instant(created_ms)?,
        submitted_at: Some(instant(created_ms)?),
        final_at: final_ms.map(instant).transpose()?,
        deadline_at: None,
    })
}
