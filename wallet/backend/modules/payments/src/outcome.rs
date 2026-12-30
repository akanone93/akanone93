// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What became of a payment (PMT-023 to PMT-026). A purchase follows the movement of its
//! quote and nothing else: while the result is not known it stays submitted, and it is never
//! sent again from here.

use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{BillerId, MovementId, QuoteId};
use kit_money::Money;

use crate::fault::Fault;
use crate::module::PaymentModule;
use crate::ports::{MovementNews, Outside};
use crate::queries::{Abandon, AwaitToken, Fail, PurchaseByQuote, Submit, Succeed, TakeOpen};
use crate::records::uuid;
use crate::{PaymentBillPaid, PaymentError, PaymentEvent, PaymentKind};

const NAME: &str = "payment.Outcome";

/// An event of `movement`.
#[derive(Clone)]
pub struct MovementSeen {
    /// The quote of the movement.
    pub quote_id: QuoteId,
    /// The movement.
    pub movement_id: MovementId,
    /// Its type.
    pub movement_type: String,
    /// Its amount.
    pub amount: Money,
    /// The party that pays, where the event names it.
    pub source_party: Option<String>,
    /// What happened.
    pub news: MovementNews,
}

/// The purchase of a quote.
struct Held {
    id: RowId,
    party: String,
    kind: PaymentKind,
    biller: String,
    movement: Option<String>,
    state: String,
    amount: i64,
    currency: String,
    returns_token: bool,
}

async fn held(tx: &mut Tx<'_>, quote: &str) -> Result<Option<Held>, Fault> {
    let found = tx.all::<PurchaseByQuote>((quote,)).await?;
    let Some(row) = found.into_iter().next() else {
        return Ok(None);
    };
    let (id, party, kind, biller, movement, state, amount, currency, returns_token) = row;
    Ok(Some(Held {
        id,
        party,
        kind: PaymentKind::of(&kind).ok_or(Fault::Damaged("kind"))?,
        biller,
        movement,
        state,
        amount,
        currency,
        returns_token,
    }))
}

/// Whether the news is of this purchase.
fn fits(held: &Held, seen: &MovementSeen) -> bool {
    let movement = seen.movement_id.to_string();
    seen.movement_type == crate::pay::movement_of(held.kind).0
        && seen.amount.minor_units() == held.amount
        && seen.amount.currency().code() == held.currency
        && seen.source_party.as_ref().is_none_or(|p| *p == held.party)
        && held.movement.as_ref().is_none_or(|m| *m == movement)
}

fn end_cause(news: MovementNews) -> Option<&'static str> {
    match news {
        MovementNews::Refused => Some("refused"),
        MovementNews::Failed => Some("failed"),
        MovementNews::Cancelled => Some("cancelled"),
        MovementNews::Expired => Some("expired"),
        MovementNews::Started | MovementNews::Completed => None,
    }
}

/// Moves the purchase along (§3.2). Every change is conditional, so a repeated or late event
/// has no second effect. False where the news contradicts what is stored.
async fn apply(
    tx: &mut Tx<'_>,
    held: &Held,
    movement: &str,
    news: MovementNews,
) -> Result<bool, Fault> {
    if held.state == "abandoned" || held.movement.as_ref().is_some_and(|m| m != movement) {
        return Ok(false);
    }
    tx.run::<Submit>((held.id, movement)).await?;
    if news == MovementNews::Completed {
        if tx.run::<Succeed>((held.id, movement)).await? > 0 {
            paid(tx, held, movement).await?;
        }
        return Ok(held.state != "failed");
    }
    if let Some(cause) = end_cause(news) {
        tx.run::<Fail>((held.id, movement, cause)).await?;
        return Ok(held.state != "succeeded");
    }
    Ok(true)
}

/// The effects of a completed payment, in the transaction that completed it.
async fn paid(tx: &mut Tx<'_>, held: &Held, movement: &str) -> Result<(), Fault> {
    if held.returns_token {
        tx.run::<AwaitToken>((held.id,)).await?;
    }
    // A shop is told by movement; `payment.billPaid` is of billers.
    if held.kind == PaymentKind::Merchant {
        return Ok(());
    }
    let id = uuid(*held.id.as_bytes())?;
    let event = PaymentEvent::BillPaid(PaymentBillPaid {
        purchase_id: id.clone(),
        biller_id: BillerId::parse(&held.biller).map_err(|_| Fault::Damaged("biller"))?,
        movement_id: MovementId::parse(movement).map_err(|_| Fault::Damaged("movement"))?,
        amount: crate::check::stored(&held.currency, held.amount)?,
    });
    kit_events::write(tx, id.as_str(), &event).await?;
    Ok(())
}

impl<O: Outside> PaymentModule<O> {
    /// Takes an event of movement. To be called for every movement event; a quote of another
    /// module changes nothing, and an event that does not fit its purchase changes nothing
    /// and alerts staff.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn movement_event(
        &self,
        ctx: &mut Context,
        seen: MovementSeen,
    ) -> Result<(), kit_contract::Refusal<PaymentError>> {
        let seen = &seen;
        self.boundaries
            .step_boundary(Boundary::new(NAME, "movement_event", Moment::BeforeChange));
        let fitted = ctx
            .transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move {
                    let Some(held) = held(tx, &seen.quote_id.to_string()).await? else {
                        return Ok(true);
                    };
                    if !fits(&held, seen) {
                        return Ok(false);
                    }
                    let movement = seen.movement_id.to_string();
                    apply(tx, &held, &movement, seen.news).await
                })
            })
            .await?;
        if !fitted {
            self.outside.alert("movement_event_does_not_fit").await;
        }
        Ok(())
    }

    /// Asks movement where the quote stands, and follows the answer. A purchase is abandoned
    /// only when no movement exists and none can follow.
    pub(crate) async fn settle_quote(&self, ctx: &mut Context, quote: &str) -> Result<(), Fault> {
        let standing = self.outside.standing(quote).await?;
        let standing = &standing;
        self.boundaries
            .step_boundary(Boundary::new(NAME, "settle_quote", Moment::BeforeChange));
        let fitted = ctx
            .transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move {
                    let Some(held) = held(tx, quote).await? else {
                        return Ok(true);
                    };
                    if let Some((movement, news)) = &standing.movement {
                        let fitted = MovementId::parse(movement).is_ok()
                            && apply(tx, &held, movement, *news).await?;
                        return Ok::<_, Fault>(fitted);
                    }
                    if !standing.may_follow {
                        tx.run::<Abandon>((held.id,)).await?;
                    }
                    Ok(true)
                })
            })
            .await?;
        if !fitted {
            self.outside.alert("movement_does_not_fit").await;
        }
        Ok(())
    }

    /// Follows purchases whose end was not told: an event may be lost and a program may stop.
    /// To be called by a timer; how many were looked at.
    ///
    /// # Errors
    /// The database or movement did not answer.
    pub async fn settle_purchases(
        &self,
        ctx: &mut Context,
        limit: u16,
    ) -> Result<usize, kit_contract::Refusal<PaymentError>> {
        let limit = i64::from(limit.clamp(1, 100));
        self.boundaries.step_boundary(Boundary::new(
            NAME,
            "settle_purchases",
            Moment::BeforeChange,
        ));
        let open = ctx
            .transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.take::<TakeOpen>((limit,)).await?) })
            })
            .await?;
        for (quote,) in &open {
            self.settle_quote(ctx, quote).await?;
        }
        Ok(open.len())
    }
}
