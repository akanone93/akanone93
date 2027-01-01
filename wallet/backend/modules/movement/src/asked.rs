// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What waits for the decision of somebody else than the payer: a second person (MOV-052), the
//! other holders of a joint wallet, and who has the phone number to which money was sent
//! (TRF-024). They read it with `movement.Get` and `movement.List` while it waits, and only what
//! they are asked to confirm. For everybody else it does not exist.

use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId, PartyId, WalletId};
use kit_money::Money;

use crate::content::{Payment, canonical, object};
use crate::engine::{Fault, Receiver, row};
use crate::exchange::act;
use crate::queries::{AskedOf, FindQuote};
use crate::reads::{Cursor, Filters, page_of};
use crate::stored::{Stored, load, load_many, wallet};
use crate::{
    Engine, Movement, MovementContent, MovementDetails, MovementError, MovementState, WalletFacts,
};

/// The most owners, wallets and claims of one person that one list looks at.
const MOST: usize = 100;

fn unknown() -> Fault {
    Fault::General(GeneralError::NotFound)
}

/// The movement without what is the payer's alone and not part of the confirmation.
fn asked(mut movement: Movement, claim: bool) -> Movement {
    movement.quote_id = None;
    movement.approval_id = None;
    movement.hold_id = None;
    movement.note_ref = None;
    movement.initiator.device_id = None;
    if claim {
        movement.total = None;
        movement.charges = Vec::new();
    }
    movement
}

/// What a claimant confirms: the money that waits, into this wallet of theirs, without charges.
pub(crate) fn claim_content(
    stored: &Stored,
    to: &WalletFacts,
    until: Instant,
) -> Result<(String, MovementContent), Fault> {
    let amount = stored.movement.received;
    let payment = Payment {
        whom: None,
        act: "payment_claim",
        quote: &stored.movement.movement_id.to_string(),
        until: &until.to_string(),
        amount,
        to_account: &to.number,
        to_name: &to.name,
        charges: Money::new(amount.currency(), 0),
        total: amount,
        exchange: None,
        ends: None,
    };
    Ok((canonical(&payment), object(&payment, until)?))
}

impl Engine {
    /// The details of a movement that waits for this person, with the content to confirm.
    ///
    /// # Errors
    /// `NotFound` for one that does not wait, or not for them.
    pub(crate) async fn asked_details(
        &self,
        ctx: &mut Context,
        id: MovementId,
        me: PartyId,
    ) -> Result<MovementDetails, Fault> {
        let cause = Cause::operation("movement.Get");
        let boundary = || Boundary::new("movement.Get", "read", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary());
        let (ends, mine) = ctx
            .transaction_boxed(cause, |tx| Box::pin(self.asked_ends(tx, id, me)))
            .await?;
        self.parts
            .directory
            .learn(ctx, "movement.Get", &ends)
            .await?;
        self.boundaries.step_boundary(boundary());
        ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move {
                let stored = load(tx, id).await?.ok_or_else(unknown)?;
                if stored.movement.state != MovementState::AwaitingApproval {
                    return Err(unknown());
                }
                let content = match mine {
                    Some(mine) => self.claim_asked(tx, &stored, mine, me).await?,
                    None => self.second_asked(tx, &stored, me).await?,
                };
                Ok(MovementDetails {
                    movement: asked(stored.movement, mine.is_some()),
                    history: Vec::new(),
                    links: Vec::new(),
                    expected_at: None,
                    records: Vec::new(),
                    content: Some(content),
                })
            })
        })
        .await
    }

    /// The wallets about which the directory must know, and for a claim the one that gets it.
    async fn asked_ends(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        me: PartyId,
    ) -> Result<(Vec<WalletId>, Option<WalletId>), Fault> {
        let stored = load(tx, id).await?.ok_or_else(unknown)?;
        if stored.movement.state != MovementState::AwaitingApproval || stored.party == me {
            return Err(unknown());
        }
        if stored.claim.is_none() {
            return Ok((vec![stored.source, wallet(stored.destination)?], None));
        }
        let claims = self.claims.as_ref().ok_or_else(unknown)?;
        let offered = claims.offered(tx, me).await?;
        let mine = offered.into_iter().find(|(movement, _)| *movement == id);
        let (_, mine) = mine.ok_or_else(unknown)?;
        Ok((vec![mine], Some(mine)))
    }

    async fn claim_asked(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        mine: WalletId,
        me: PartyId,
    ) -> Result<MovementContent, Fault> {
        let claim = stored.claim.ok_or_else(unknown)?;
        if self.now() >= claim.until_ms {
            return Err(unknown());
        }
        let to = self.parts.directory.wallet(tx, mine).await?;
        let to = to.filter(|to| to.owner == me);
        let to = to.ok_or(MovementError::DestinationNotUsable)?;
        let until = Instant::from_unix_millis(claim.until_ms);
        let until = until.map_err(|_| Fault::Damaged("instant"))?;
        Ok(claim_content(stored, &to, until)?.1)
    }

    async fn second_asked(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        me: PartyId,
    ) -> Result<MovementContent, Fault> {
        let (may, until) = self.may_second(tx, stored, me).await?.ok_or_else(unknown)?;
        if !may || self.now() >= until {
            return Err(unknown());
        }
        let to = self.parts.directory.wallet(tx, wallet(stored.destination)?);
        let to = to.await?.ok_or(MovementError::DestinationNotUsable)?;
        let to = crate::approval::receiver(to);
        self.content_of(tx, stored, &to).await
    }

    /// One page of what waits for this person, the newest first.
    pub(crate) async fn asked_page(
        &self,
        tx: &mut Tx<'_>,
        me: PartyId,
        filters: &Filters,
    ) -> Result<(Vec<Movement>, Option<Cursor>), Fault> {
        let asks = self.parts.directory.asks(tx, me).await?;
        let claims = match &self.claims {
            Some(claims) => claims.offered(tx, me).await?,
            None => Vec::new(),
        };
        let owners = asks.owners.iter().take(MOST);
        let (owners, rules): (Vec<String>, Vec<String>) = owners
            .map(|(owner, rule)| (owner.to_string(), rule.clone()))
            .unzip();
        let wallets = asks.wallets.iter().take(MOST);
        let wallets: Vec<RowId> = wallets.map(|id| row(id.to_bytes())).collect();
        let claims = claims.iter().take(MOST);
        let claims: Vec<RowId> = claims.map(|(id, _)| row(id.to_bytes())).collect();
        let party = me.to_string();
        let asked_for = (
            party.as_str(),
            self.now(),
            &owners[..],
            &rules[..],
            &wallets[..],
            &claims[..],
            filters.after.created_ms,
            RowId::new(filters.after.id),
            i64::from(filters.size.saturating_add(1)),
        );
        let found = tx.all::<AskedOf>(asked_for).await?;
        let (ids, more) = page_of(found, filters.size)?;
        let stored = load_many(tx, &ids).await?;
        let (stored, next) = Cursor::sorted(stored, more);
        let movements = stored.into_iter().map(|one| {
            let claim = one.claim.is_some();
            asked(one.movement, claim)
        });
        Ok((movements.collect(), next))
    }

    /// The content that has to be confirmed, written again, and whether the stronger approval
    /// is asked.
    pub(crate) async fn written(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        to: &Receiver,
    ) -> Result<(String, bool), Fault> {
        self.with_payment(tx, stored, to, |payment, _, plus| {
            Ok((canonical(payment), plus))
        })
        .await
    }

    /// The same content as a message, for whoever is asked to confirm it.
    pub(crate) async fn content_of(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        to: &Receiver,
    ) -> Result<MovementContent, Fault> {
        self.with_payment(tx, stored, to, |payment, until, _| object(payment, until))
            .await
    }

    async fn with_payment<T>(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        to: &Receiver,
        give: impl FnOnce(&Payment<'_>, Instant, bool) -> Result<T, Fault> + Send,
    ) -> Result<T, Fault> {
        let movement = &stored.movement;
        let quote = movement.quote_id.ok_or(Fault::Damaged("quote"))?;
        let found = tx.optional::<FindQuote>((row(quote.to_bytes()),)).await?;
        let found = found.ok_or(Fault::Damaged("quote"))?;
        let until = Instant::from_unix_millis(found.12).map_err(|_| Fault::Damaged("instant"))?;
        let owner = stored.party.to_string();
        let payer = match stored.helper {
            Some(_) => {
                let facts = self.parts.directory.wallet(tx, stored.source).await?;
                Some(facts.ok_or(MovementError::SourceNotUsable)?.name)
            }
            None => None,
        };
        let payment = Payment {
            whom: payer.as_deref().map(|name| (owner.as_str(), name)),
            exchange: stored.exchange_shown(),
            ends: crate::quote_answer::order_ends(
                movement.movement_type.as_str(),
                found.14,
                stored.service.as_ref().map(|served| served.lifetime_ms),
            )?,
            act: act(movement.movement_type.as_str()),
            quote: &quote.to_string(),
            until: &until.to_string(),
            amount: movement.amount,
            to_account: &to.account,
            to_name: &to.name,
            charges: stored.fee.checked_add(stored.tax)?,
            total: movement.total.ok_or(Fault::Damaged("total"))?,
        };
        give(&payment, until, found.13 == "approve_plus")
    }
}
