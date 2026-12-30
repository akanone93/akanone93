// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Movements that a module starts on a signed rule or on the statement of a connector
//! (proofs.md §13.2): card clearings, credits during a dispute, chargebacks and the recovery of
//! debts. This file draws the quote; [`crate::owed_booking`] carries it out.

use kit_contract::EntityRef;
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MerchantId, MovementId, PartyId, QuoteId, WalletId};
use kit_money::{Currency, Money};

use crate::booking::CALL_MS;
use crate::engine::{Engine, Fault, row, wallet_of};
use crate::queries::{DebtOf, OwedPayers, OwnerOf, PutOwedQuote};
use crate::quote::code;
use crate::stored::{load, wallet as wallet_id};
use crate::{
    MovementAmountMode, MovementApprovalLevel, MovementEndpoint, MovementEndpointKind,
    MovementError, MovementQuote, MovementRelation, MovementVersion, QuoteRequest, QuoteResponse,
};

/// The recovery of a debt, the only type that takes from `1320` (MOV-104).
pub(crate) const RECOVERY: &str = "debt_recovery";
/// Money that a card scheme or a decision takes back.
pub(crate) const CHARGEBACK: &str = "chargeback";
/// A payment by card that a shop has cleared.
pub(crate) const CLEARED: &str = "card_payment";
const CREDIT: &str = "dispute_credit";
const CREDIT_BACK: &str = "dispute_credit_back";

/// What a genuine statement of a connector says of a card clearing or a chargeback.
#[derive(Clone, Debug)]
pub struct Stated {
    /// The connector that signed it.
    pub connector: String,
    /// The reference of the network or processor, one for each booking.
    pub external_ref: String,
    /// `card_payment` or `chargeback`.
    pub movement_type: String,
    /// What was cleared or taken back.
    pub amount: Money,
}

/// Whether movements of this type begin on a rule or a statement and in no other way.
pub(crate) fn is_owed(movement_type: &str) -> bool {
    matches!(
        movement_type,
        RECOVERY | CHARGEBACK | CLEARED | CREDIT | CREDIT_BACK
    )
}

/// One side of such a movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// An account of the institution.
    Own(&'static str),
    Wallet(WalletId),
    Merchant(MerchantId),
}

fn end(endpoint: &MovementEndpoint, field: &'static str) -> Result<End, Fault> {
    let invalid = || Fault::invalid(field);
    match endpoint.kind {
        MovementEndpointKind::Wallet => Ok(End::Wallet(wallet_of(endpoint, field)?)),
        MovementEndpointKind::Merchant => {
            let plain = endpoint.account_id.is_none() && endpoint.account_code.is_none();
            let reference = endpoint.reference.as_ref().filter(|_| plain);
            let merchant = reference.and_then(|of| MerchantId::parse(&of.to_string()).ok());
            merchant.map(End::Merchant).ok_or_else(invalid)
        }
        MovementEndpointKind::System => {
            let plain = endpoint.account_id.is_none() && endpoint.reference.is_none();
            let named = endpoint.account_code.as_ref().filter(|_| plain);
            let mut known = ["1110", "1320", "1330"].into_iter();
            named
                .and_then(|named| known.find(|one| *one == named.as_str()))
                .map(End::Own)
                .ok_or_else(invalid)
        }
        _ => Err(invalid()),
    }
}

/// Whether this module may start this type between these ends. The database holds the same table.
fn fits(module: &str, kind: &str, from: End, to: End) -> bool {
    use End::{Merchant, Own, Wallet};
    let may = module == "cards" || (module == "settlement" && kind == RECOVERY);
    may && matches!(
        (kind, from, to),
        (RECOVERY, Wallet(_) | Merchant(_), Own("1320"))
            | (CLEARED, Wallet(_), Own("1110"))
            | (CREDIT, Own("1330"), Wallet(_))
            | (CREDIT_BACK, Wallet(_), Own("1330"))
            | (CHARGEBACK, Own("1110"), Own("1330") | Wallet(_))
            | (CHARGEBACK, Merchant(_), Own("1110") | Wallet(_))
    )
}

/// What the quote keeps of its ends.
struct Drawn {
    from: Option<&'static str>,
    to: Option<&'static str>,
    source: RowId,
    destination: RowId,
    parties: (PartyId, PartyId),
    owner: String,
    merchant: Option<MerchantId>,
}

/// What pays, in the order in which it is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Payer {
    /// Money of a merchant that is not settled, `2210`.
    Unsettled,
    /// Its reserve, `2220`.
    Reserve,
    /// The wallet.
    Wallet,
}

/// What each payer has, and what the wallet keeps back.
pub(crate) struct Funds {
    pub(crate) payers: Vec<(Payer, i64)>,
    pub(crate) kept: i64,
}

impl Funds {
    pub(crate) fn sum(&self) -> i64 {
        let units = self.payers.iter().map(|(_, units)| *units);
        units.fold(0, i64::saturating_add)
    }
}

impl Engine {
    /// The quote of a movement on a rule or a statement. The recovery of a debt takes at most
    /// what is owed and what is there; for the others a shortfall is found when they are booked.
    pub(crate) async fn quote_owed(
        &self,
        ctx: &mut Context,
        module: &'static str,
        request: &QuoteRequest,
    ) -> Result<QuoteResponse, Fault> {
        let kind = request.movement_type.as_str();
        let extra = !request.parts.is_empty()
            || request.second_person.is_some()
            || request.structured_reference.is_some()
            || request.service_step
            || request.amount_mode != MovementAmountMode::Send;
        let (from, to) = (
            end(&request.source, "source")?,
            end(&request.destination, "destination")?,
        );
        if extra || !fits(module, kind, from, to) {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let related = match kind {
            CHARGEBACK => Some(MovementRelation::ChargesBack),
            CREDIT | CREDIT_BACK => Some(MovementRelation::Corrects),
            _ => None,
        };
        if request.relation != related || request.parent_id.is_some() != related.is_some() {
            return Err(Fault::invalid("parent_id"));
        }
        request.amount.require_positive()?;
        let named: Vec<WalletId> = [from, to]
            .into_iter()
            .filter_map(|end| match end {
                End::Wallet(wallet) => Some(wallet),
                End::Own(_) | End::Merchant(_) => None,
            })
            .collect();
        let directory = &self.parts.directory;
        directory.learn(ctx, "movement.Quote", &named).await?;
        self.boundaries.step_boundary(Boundary::new(
            "movement.Quote",
            "quote_owed",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("movement.Quote"), |tx| {
            Box::pin(self.draw_owed(tx, module, request, (from, to)))
        })
        .await
    }

    async fn draw_owed(
        &self,
        tx: &mut Tx<'_>,
        module: &'static str,
        request: &QuoteRequest,
        ends: (End, End),
    ) -> Result<QuoteResponse, Fault> {
        let kind = request.movement_type.as_str();
        let id = QuoteId::new(&*self.parts.clock, &*self.parts.random);
        let drawn = self.owed_ends(tx, id, request.parent_id, ends).await?;
        let amount = if kind == RECOVERY {
            self.recoverable(tx, &drawn, request.amount).await?
        } else {
            request.amount
        };
        let now = self.parts.clock.now();
        let expires = Instant::from_unix_millis(self.now().saturating_add(CALL_MS))
            .map_err(|_| Fault::Damaged("instant"))?;
        let (party, other) = (drawn.parties.0.to_string(), drawn.parties.1.to_string());
        tx.optional::<PutOwedQuote>((
            row(id.to_bytes()),
            kind,
            module,
            party.as_str(),
            drawn.source,
            drawn.destination,
            other.as_str(),
            drawn.from,
            drawn.to,
            drawn.owner.as_str(),
            drawn.merchant.map(|merchant| row(merchant.to_bytes())),
            request.parent_id.map(|parent| row(parent.to_bytes())),
            amount.currency().code(),
            amount.minor_units(),
            now.unix_millis(),
            expires.unix_millis(),
        ))
        .await?;
        Ok(QuoteResponse {
            quote: owed_quote(request, id, amount, (now, expires))?,
        })
    }

    /// The ends as the database keeps them. Who pays is the owner of a debt; where nobody here
    /// pays it is the holder who is credited, also where only the credit of that holder ends.
    async fn owed_ends(
        &self,
        tx: &mut Tx<'_>,
        id: QuoteId,
        parent: Option<MovementId>,
        (from, to): (End, End),
    ) -> Result<Drawn, Fault> {
        let own = |end| match end {
            End::Own(account) => Some(account),
            End::Wallet(_) | End::Merchant(_) => None,
        };
        let receiver = match to {
            End::Wallet(wallet) => Some(wallet),
            End::Own("1330") if own(from).is_some() => {
                let parent = parent.ok_or(Fault::invalid("parent_id"))?;
                let parent = load(tx, parent).await?;
                let parent = parent.ok_or(MovementError::DestinationNotUsable)?;
                Some(wallet_id(parent.destination)?)
            }
            End::Own(_) | End::Merchant(_) => None,
        };
        let receiver = match receiver {
            Some(wallet) => {
                let known = self.owed_party(tx, wallet).await?;
                let known = known.ok_or(MovementError::DestinationNotUsable)?;
                Some((wallet, known))
            }
            None => None,
        };
        let payer = match from {
            End::Own(_) => None,
            End::Wallet(wallet) => {
                let known = self.owed_party(tx, wallet).await?;
                let (party, owner) = known.ok_or(MovementError::SourceNotUsable)?;
                Some((wallet, party, owner, None))
            }
            End::Merchant(merchant) => {
                let found = match &self.merchants {
                    // A merchant that has left still owes, so `active` is not asked for.
                    Some(port) => port.merchant(tx, merchant).await?,
                    None => None,
                };
                let found = found.filter(|found| found.merchant == merchant);
                let found = found.ok_or(MovementError::SourceNotUsable)?;
                let owner = Self::owner(tx, found.wallet).await?;
                let owner = owner.filter(|owner| *owner == merchant.to_string());
                let owner = owner.ok_or(MovementError::SourceNotUsable)?;
                Some((found.wallet, found.party, owner, Some(merchant)))
            }
        };
        let blank = row(id.to_bytes());
        let (source, party, owner, merchant) = match (&payer, &receiver) {
            (Some((wallet, party, owner, merchant)), _) => {
                (row(wallet.to_bytes()), *party, owner.clone(), *merchant)
            }
            (None, Some((_, (party, owner)))) => (blank, *party, owner.clone(), None),
            (None, None) => return Err(Fault::invalid("source")),
        };
        let (destination, other) = match &receiver {
            Some((wallet, (party, _))) => (row(wallet.to_bytes()), *party),
            None => (blank, party),
        };
        Ok(Drawn {
            from: own(from),
            to: own(to),
            source,
            destination,
            parties: (party, other),
            owner,
            merchant,
        })
    }

    /// The person behind a wallet of a customer, and the owner that the wallet names.
    async fn owed_party(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
    ) -> Result<Option<(PartyId, String)>, Fault> {
        let facts = self.parts.directory.wallet(tx, wallet).await?;
        let owner = Self::owner(tx, wallet).await?;
        Ok(facts.map(|facts| facts.owner).zip(owner))
    }

    async fn owner(tx: &mut Tx<'_>, wallet: WalletId) -> Result<Option<String>, Fault> {
        let found = tx.optional::<OwnerOf>((row(wallet.to_bytes()),)).await?;
        Ok(found.and_then(|(owner,)| owner))
    }

    /// What can be recovered now: never more than is owed, nor than is there and not held.
    async fn recoverable(
        &self,
        tx: &mut Tx<'_>,
        drawn: &Drawn,
        asked: Money,
    ) -> Result<Money, Fault> {
        let currency = asked.currency();
        let debt = tx
            .optional::<DebtOf>((drawn.owner.as_str(), currency.code()))
            .await?;
        let (debt,) = debt.ok_or(Fault::Damaged("debt"))?;
        let merchant = drawn.merchant.map(|_| drawn.owner.as_str());
        let funds = self
            .funds(tx, RECOVERY, currency, (drawn.source, merchant))
            .await?;
        let units = asked.minor_units().min(debt).min(funds.sum());
        if units <= 0 {
            return Err(MovementError::AmountOutOfRange {
                minimum: Money::new(currency, 0),
                maximum: Money::new(currency, 0),
            }
            .into());
        }
        Ok(Money::new(currency, units))
    }

    /// What the payers have now, in the order in which they are taken.
    pub(crate) async fn funds(
        &self,
        tx: &mut Tx<'_>,
        kind: &str,
        currency: Currency,
        (source, merchant): (RowId, Option<&str>),
    ) -> Result<Funds, Fault> {
        let found = tx
            .all::<OwedPayers>((kind, currency.code(), source, merchant))
            .await?;
        let mut funds = Funds {
            payers: Vec::with_capacity(found.len()),
            kept: 0,
        };
        for (place, units) in found {
            let one = match place.as_str() {
                "2210" => (Payer::Unsettled, units),
                "2220" => (Payer::Reserve, units),
                "wallet" => {
                    let wallets = &self.parts.wallets;
                    let has = wallets.spendable(tx, wallet_id(source)?).await?;
                    if has.free.currency() != currency {
                        return Err(MovementError::SourceNotUsable.into());
                    }
                    funds.kept = has.kept.minor_units();
                    (Payer::Wallet, has.free.minor_units())
                }
                _ => return Err(Fault::Damaged("place")),
            };
            funds.payers.push(one);
        }
        Ok(funds)
    }
}

fn owed_quote(
    request: &QuoteRequest,
    id: QuoteId,
    amount: Money,
    (now, expires_at): (Instant, Instant),
) -> Result<MovementQuote, Fault> {
    Ok(MovementQuote {
        quote_id: id,
        movement_type: request.movement_type.clone(),
        source: request.source.clone(),
        destination: request.destination.clone(),
        amount_mode: request.amount_mode,
        amount,
        received: amount,
        charges: Vec::new(),
        total: amount,
        rate: None,
        route: None,
        arrives_from: now,
        arrives_to: now,
        executes_on: None,
        approval_level: MovementApprovalLevel::Approve,
        // Nobody confirms it: it rests on its rule or its statement.
        content: None,
        commission: None,
        second_person: None,
        service_step: false,
        structured_reference: None,
        warnings: Vec::new(),
        versions: vec![MovementVersion {
            kind: code("definition")?,
            code: request.movement_type.clone(),
            version: 1,
        }],
        expires_at,
    })
}

/// The owner of a debt as an entity.
pub(crate) fn entity(owner: &str) -> Result<EntityRef, Fault> {
    EntityRef::parse(owner).map_err(|_| Fault::Damaged("owner"))
}
