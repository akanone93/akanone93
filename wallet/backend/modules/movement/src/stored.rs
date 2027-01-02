// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stored movement, read in the transaction that works on it.

use core::fmt::Write as _;

use kit_contract::{EntityRef, Hash};
use kit_db::{RowId, Tx};
use kit_ids::{
    ApprovalId, DeviceId, HoldId, Instant, MandateId, MovementId, MovementReference,
    OutsideAccountId, PartnerId, PartyId, PrivateTextId, QuoteId, WalletId,
};
use kit_money::{Currency, Money};

use crate::MovementRelation;
use crate::counter::Counter;
use crate::definitions::CASH_BY_CODE;
use crate::engine::{Fault, row};
use crate::exchange::Exchanged;
use crate::payee::outside_kind;
use crate::queries::ReversalOf;
use crate::queries::{
    ClaimsOf, CountersOf, Exchanges, Find, FindMore, HelpersOf, Services, Travel, Uses,
};
use crate::quote::code;
use crate::taxes::{TAX_MARK, Taxes, cut, taxes};
use crate::{
    Movement, MovementCharge, MovementEndpoint, MovementEndpointKind, MovementInitiator,
    MovementInitiatorKind, MovementOutcome, MovementPayer, MovementProofClass, MovementState,
};

/// The module that owns the service of a movement.
#[derive(Clone)]
pub(crate) struct Served {
    pub(crate) module: String,
    pub(crate) lifetime_ms: i64,
}

impl Stored {
    /// The margin of an exchange.
    pub(crate) fn margin(&self) -> Option<Money> {
        self.exchange.as_ref().map(|given| given.margin)
    }

    /// What the content of an exchange shows beside the amounts of every payment.
    pub(crate) fn exchange_shown(&self) -> Option<(Money, String)> {
        let given = self.exchange.as_ref();
        given.map(|given| (given.received, given.text.clone()))
    }
}

/// The terms of a claim.
#[derive(Clone, Copy)]
pub(crate) struct Claim {
    pub(crate) until_ms: i64,
    pub(crate) give_back: bool,
}

/// A movement as the database holds it.
#[derive(Clone)]
pub(crate) struct Stored {
    pub(crate) movement: Movement,
    pub(crate) party: PartyId,
    pub(crate) source: WalletId,
    /// A wallet, or for money sent out an account outside.
    pub(crate) destination: RowId,
    pub(crate) destination_party: PartyId,
    pub(crate) fee: Money,
    pub(crate) tax: Money,
    /// What is due of each tax, by its name.
    pub(crate) taxes: Taxes,
    pub(crate) approval_hash: [u8; 32],
    pub(crate) created_ms: i64,
    /// Present for an exchange.
    pub(crate) exchange: Option<Exchanged>,
    /// Present for money that waits, or has waited, for a claimant.
    pub(crate) claim: Option<Claim>,
    /// Present for a movement that waits for a service.
    pub(crate) service: Option<Served>,
    /// Of a payment to a merchant or a refund: the merchant and its account.
    pub(crate) shop: Option<crate::shop::Shop>,
    /// What the payer lacked and now owes.
    pub(crate) shortfall: Option<i64>,
    /// The adult who has paid for the payer.
    pub(crate) helper: Option<PartyId>,
    /// Whether a program of the payer has started it.
    pub(crate) program: bool,
    /// The outlet of an agent at which it was started.
    pub(crate) counter: Option<Counter>,
}

fn instant(ms: i64) -> Result<Instant, Fault> {
    Instant::from_unix_millis(ms).map_err(|_| Fault::Damaged("instant"))
}

pub(crate) fn wallet(id: RowId) -> Result<WalletId, Fault> {
    WalletId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("wallet"))
}

/// The account of the institution at which money of this type arrives.
fn arrives_at(kind: &str) -> Option<&'static str> {
    crate::receiving::arriving_at(kind)
}

pub(crate) fn institution(account: &str) -> Result<MovementEndpoint, Fault> {
    Ok(MovementEndpoint {
        kind: MovementEndpointKind::System,
        reference: None,
        account_id: None,
        account_code: Some(code(account)?),
    })
}

pub(crate) fn endpoint(id: WalletId) -> Result<MovementEndpoint, Fault> {
    let reference = EntityRef::parse(&id.to_string()).map_err(|_| Fault::Damaged("endpoint"))?;
    Ok(MovementEndpoint {
        kind: MovementEndpointKind::Wallet,
        reference: Some(reference),
        account_id: None,
        account_code: None,
    })
}

pub(crate) fn outside(kind: MovementEndpointKind, id: RowId) -> Result<MovementEndpoint, Fault> {
    let account = id_of(id, OutsideAccountId::from_bytes)?;
    let reference = EntityRef::parse(&account.to_string());
    Ok(MovementEndpoint {
        kind,
        reference: Some(reference.map_err(|_| Fault::Damaged("endpoint"))?),
        account_id: None,
        account_code: None,
    })
}

/// The merchant that pays or is paid.
pub(crate) fn merchant_end(id: RowId) -> Result<MovementEndpoint, Fault> {
    let merchant = id_of(id, kit_ids::MerchantId::from_bytes)?;
    let reference = EntityRef::parse(&merchant.to_string());
    Ok(MovementEndpoint {
        kind: MovementEndpointKind::Merchant,
        reference: Some(reference.map_err(|_| Fault::Damaged("endpoint"))?),
        account_id: None,
        account_code: None,
    })
}

fn partner(id: RowId) -> Result<MovementEndpoint, Fault> {
    let partner = id_of(id, PartnerId::from_bytes)?;
    let reference = EntityRef::parse(&partner.to_string());
    Ok(MovementEndpoint {
        kind: MovementEndpointKind::Partner,
        reference: Some(reference.map_err(|_| Fault::Damaged("endpoint"))?),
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

pub(crate) fn id_of<T, E>(id: RowId, make: fn([u8; 16]) -> Result<T, E>) -> Result<T, Fault> {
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
                tax: charge.starts_with(TAX_MARK),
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

/// Names the adult who has paid, and for whom (PTY-123).
fn acted_by(stored: &mut Stored, person: PartyId) -> Result<(), Fault> {
    let owner = EntityRef::parse(&stored.party.to_string());
    stored.movement.initiator.party_id = Some(person);
    stored.movement.initiator.acting_for = Some(owner.map_err(|_| Fault::Damaged("party"))?);
    stored.helper = Some(person);
    Ok(())
}

/// Reads these movements with two statements, in the order of their IDs.
pub(crate) async fn load_many(tx: &mut Tx<'_>, ids: &[RowId]) -> Result<Vec<Stored>, Fault> {
    let found = tx.all::<Find>((ids,)).await?;
    let more = tx.all::<FindMore>((ids,)).await?;
    if found.len() != more.len() {
        return Err(Fault::Damaged("movement"));
    }
    let uses = tx.all::<Uses>((ids,)).await?;
    let travel = tx.all::<Travel>((ids,)).await?;
    let services = tx.all::<Services>((ids,)).await?;
    let helpers = tx.all::<HelpersOf>((ids,)).await?;
    let counters = tx.all::<CountersOf>((ids,)).await?;
    let claims = tx.all::<ClaimsOf>((ids,)).await?;
    let shops = tx.all::<crate::queries::Shops>((ids,)).await?;
    let exchanges = tx.all::<Exchanges>((ids,)).await?;
    let both = found.iter().zip(&more);
    let read = both.map(|(found, more)| {
        let id = id_of(more.11, MovementId::from_bytes)?;
        let mut stored = assemble(id, found, more)?;
        if let Some((_, mandate, execution, hash, program)) =
            uses.iter().find(|used| used.0 == more.11)
        {
            let movement = &mut stored.movement;
            movement.proof_class = MovementProofClass::Mandate;
            movement.proof_hash = Some(hash_of(*hash.as_bytes())?);
            stored.program = *program;
            movement.mandate_id = Some(id_of(*mandate, MandateId::from_bytes)?);
            movement.execution =
                Some(u32::try_from(*execution).map_err(|_| Fault::Damaged("execution"))?);
        }
        if let Some(way) = travel.iter().find(|way| way.0 == more.11) {
            on_its_way(&mut stored.movement, way)?;
        }
        if let Some((_, module, lifetime_ms, captured)) =
            services.iter().find(|one| one.0 == more.11)
        {
            stored.service = Some(Served {
                module: module.clone(),
                lifetime_ms: *lifetime_ms,
            });
            as_booked(&mut stored, *captured)?;
        }
        if let Some((_, person)) = helpers.iter().find(|one| one.0 == more.11) {
            acted_by(&mut stored, party(person)?)?;
        }
        if let Some(counter) = Counter::of(more.11, &counters)? {
            if counter.actor != stored.party {
                acted_by(&mut stored, counter.actor)?;
            }
            stored.movement.counter = Some(counter.here.shown.clone());
            stored.counter = Some(counter);
        }
        if let Some((_, merchant, account)) = shops.iter().find(|one| one.0 == more.11) {
            stored.shop = Some(crate::shop::Shop::read(*merchant, account)?);
        }
        if let Some((_, currency, received, margin, text)) =
            exchanges.iter().find(|one| one.0 == more.11)
        {
            let currency = Currency::parse(currency).map_err(|_| Fault::Damaged("currency"))?;
            let received = Money::new(currency, *received);
            stored.movement.received = received;
            stored.exchange = Some(Exchanged {
                received,
                margin: Money::new(stored.movement.amount.currency(), *margin),
                text: text.clone(),
            });
        }
        if let Some((_, until_ms, give_back, claimant)) = claims.iter().find(|one| one.0 == more.11)
        {
            stored.claim = Some(Claim {
                until_ms: *until_ms,
                give_back: *give_back,
            });
            if let Some(claimant) = claimant {
                stored.destination_party = party(claimant)?;
            }
        }
        Ok(stored)
    });
    let mut all = read.collect::<Result<Vec<_>, Fault>>()?;
    show_reversals(tx, ids, &mut all).await?;
    crate::owed_booking::show_owed(tx, ids, &mut all).await?;
    crate::container_read::show_items(tx, ids, &mut all).await?;
    Ok(all)
}

/// A service that was given only in part shows what was booked: the captured part of the
/// amount with its share of the charges.
fn as_booked(stored: &mut Stored, captured: i64) -> Result<(), Fault> {
    let whole = stored.movement.amount.minor_units();
    if stored.movement.state != MovementState::Completed || captured >= whole {
        return Ok(());
    }
    let part = |money: Money| share(money, captured, whole);
    let amount = Money::new(stored.movement.amount.currency(), captured);
    for line in &mut stored.movement.charges {
        line.amount = part(line.amount)?;
    }
    stored.fee = part(stored.fee)?;
    stored.tax = part(stored.tax)?;
    stored.taxes = cut(&stored.taxes, 0, stored.tax.minor_units())?;
    let total = amount.checked_add(stored.fee)?.checked_add(stored.tax)?;
    stored.movement.amount = amount;
    stored.movement.received = amount;
    stored.movement.total = Some(total);
    Ok(())
}

/// The share of a charge that goes with `part` of `whole`, rounded down.
pub(crate) fn share(charge: Money, part: i64, whole: i64) -> Result<Money, Fault> {
    let units = i128::from(charge.minor_units())
        .checked_mul(i128::from(part))
        .and_then(|product| product.checked_div(i128::from(whole)))
        .and_then(|units| i64::try_from(units).ok())
        .ok_or(Fault::Damaged("share"))?;
    Ok(Money::new(charge.currency(), units))
}

/// Route, deadline, reference of the network and whether the outcome is known.
fn on_its_way(movement: &mut Movement, way: &<Travel as kit_db::Query>::Row) -> Result<(), Fault> {
    let (_, _, deadline, connector, .., done, network_ref, _) = way;
    movement.deadline_at = Some(instant(*deadline)?);
    movement.route = connector.as_deref().map(code).transpose()?;
    movement.network_ref = network_ref.as_deref().map(code).transpose()?;
    let open = matches!(
        movement.state,
        MovementState::Dispatched | MovementState::Pending
    );
    if open && done.is_none() {
        movement.outcome = MovementOutcome::Unknown;
    }
    Ok(())
}

type Found = <Find as kit_db::Query>::Row;
type More = <FindMore as kit_db::Query>::Row;

/// The wallets and persons of a stored movement.
struct Ends {
    owner: PartyId,
    source: WalletId,
    destination: RowId,
}

fn assemble(id: MovementId, found: &Found, more: &More) -> Result<Stored, Fault> {
    let currency = Currency::parse(&found.10).map_err(|_| Fault::Damaged("currency"))?;
    let ends = Ends {
        owner: party(&found.5)?,
        source: wallet(found.7)?,
        destination: found.8,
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
        exchange: None,
        claim: None,
        service: None,
        shop: None,
        helper: None,
        program: false,
        counter: None,
        shortfall: None,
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
        source: match arrives_at(kind) {
            Some(account) => institution(account)?,
            None => endpoint(ends.source)?,
        },
        destination: match outside_kind(kind) {
            Some(kind) => outside(kind, ends.destination)?,
            None if matches!(kind.as_str(), "partner_payment" | CASH_BY_CODE) => {
                partner(ends.destination)?
            }
            // Money received without a receiver waits on the account of what is not clear.
            None if ends.destination.as_bytes() == &id.to_bytes() => institution("2900")?,
            None => endpoint(wallet(ends.destination)?)?,
        },
        amount: money(amount),
        received: money(received),
        total: Some(money(total)),
        charges: charges(codes, amounts, payers, currency)?,
        rate: None,
        // Money received has no quote and no approval of its own.
        quote_id: match arrives_at(kind) {
            Some(_) => None,
            None => Some(id_of(quote, QuoteId::from_bytes)?),
        },
        approval_id: match arrives_at(kind) {
            Some(_) => None,
            None => Some(id_of(approval, ApprovalId::from_bytes)?),
        },
        hold_id: hold.map(|id| id_of(id, HoldId::from_bytes)).transpose()?,
        proof_class: match arrives_at(kind) {
            Some(_) => MovementProofClass::Inbound,
            None => MovementProofClass::Person,
        },
        proof_hash: Some(hash_of(*hash.as_bytes())?),
        mandate_id: None,
        execution: None,
        route: None,
        network_ref: None,
        parent_id: None,
        relation: None,
        structured_reference: more.12.as_deref().map(code).transpose()?,
        note_ref: note
            .map(|id| id_of(id, PrivateTextId::from_bytes))
            .transpose()?,
        created_at: instant(created_ms)?,
        submitted_at: Some(instant(created_ms)?),
        final_at: final_ms.map(instant).transpose()?,
        deadline_at: None,
        counter: None,
    })
}

/// A reversal has no quote and no confirmation of a person: two staff made it.
async fn show_reversals(tx: &mut Tx<'_>, ids: &[RowId], all: &mut [Stored]) -> Result<(), Fault> {
    if !all
        .iter()
        .any(|one| one.movement.movement_type.as_str() == "reversal")
    {
        return Ok(());
    }
    let found = tx.all::<ReversalOf>((ids,)).await?;
    for (id, original, staff) in found {
        let id = id_of(id, MovementId::from_bytes)?;
        let Some(one) = all.iter_mut().find(|one| one.movement.movement_id == id) else {
            continue;
        };
        let movement = &mut one.movement;
        movement.quote_id = None;
        movement.approval_id = None;
        movement.proof_class = MovementProofClass::Staff;
        movement.parent_id = Some(id_of(original, MovementId::from_bytes)?);
        movement.relation = Some(MovementRelation::Reverses);
        movement.initiator.kind = MovementInitiatorKind::Staff;
        movement.initiator.module = None;
        movement.initiator.staff_id = staff.parse().ok();
    }
    Ok(())
}
