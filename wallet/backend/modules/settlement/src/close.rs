// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Building a batch (settlement.md 4.1). Lines and balances are read first; the cut-off, the
//! sums, the movements and the hold are then stored in one transaction, under the lock of the
//! counterparty. Who finds the open batch gone stores nothing.

use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::Instant as At;
use kit_money::Ppm;
use serde_json::{Value, json};

use crate::calc::{self, Figures, Inputs, Sums, add, sub};
use crate::fault::{Fault, down, not_found};
use crate::module::{SettlementModule, cause, currency, hold, publish, stored};
use crate::ports::{Balances, Outside, Statement, Terms};
use crate::queries::{
    CarriedWaiting, Carry, Decide, Differs, History, InsertLines, InsertOpen, LockCounterparty,
    NewerFrom, NextVersion, OpenBatch, OpenException, ReserveInsert, ReserveOpen, ReserveUpdate,
    SetRequest,
};
use crate::{SettlementBatchClosed, SettlementBatchKind, SettlementError, SettlementEvent};

/// The counterparty of a currency as it is stored.
pub(crate) type Party = (String, String, String, bool, bool);
/// A version of an agreement as it is stored.
pub(crate) type Version = (
    i32,
    i32,
    i64,
    i32,
    i32,
    i64,
    String,
    Option<String>,
    bool,
    Option<i64>,
);

/// What the owner or the staff have confirmed for a payout at once.
#[derive(Debug, Clone)]
pub(crate) struct Instant {
    pub(crate) caller: String,
    pub(crate) key: String,
    pub(crate) content: String,
    pub(crate) amount: i64,
    pub(crate) charge: i64,
    pub(crate) pay_to: &'static str,
    pub(crate) destination_id: Option<String>,
    pub(crate) prepared_by: Option<String>,
}

/// What a cut-off would give now.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Preview {
    pub(crate) payout: i64,
    pub(crate) charge: i64,
}

pub(crate) struct Open {
    pub(crate) id: String,
    pub(crate) seq_from: i64,
    pub(crate) party: Party,
    pub(crate) version: Version,
    pub(crate) until: Option<i64>,
}

pub(crate) struct Seen {
    pub(crate) statement: Statement,
    pub(crate) balances: Balances,
    pub(crate) terms: Terms,
    /// What a delayed batch may hold was posted before this.
    pub(crate) bound: Option<At>,
}

pub(crate) struct Reserve {
    pub(crate) updates: Vec<Value>,
    pub(crate) released: i64,
    pub(crate) left: i64,
}

impl<O: Outside> SettlementModule<O> {
    /// Ensures that there is an open batch and returns it with its agreement.
    async fn open(
        &self,
        ctx: &mut Context,
        counterparty: &str,
        money: &str,
    ) -> Result<Open, Fault> {
        let fresh = kit_ids::SettlementBatchId::new(&*self.clock, &*self.random).to_string();
        let fresh = fresh.as_str();
        ctx.transaction_boxed(cause("settlement.Open"), |tx| {
            Box::pin(async move {
                let party = tx
                    .optional::<LockCounterparty>((counterparty, money))
                    .await?;
                let party: Party = party.ok_or_else(not_found)?;
                if tx
                    .optional::<OpenBatch>((counterparty, money))
                    .await?
                    .is_none()
                {
                    open_next(tx, fresh, (counterparty, money), &party, (None, None)).await?;
                }
                let open = tx.optional::<OpenBatch>((counterparty, money)).await?;
                let (id, number, seq_from, _) = open.ok_or(Fault::Damaged("batch"))?;
                let agreement = party.2.as_str();
                let version = tx
                    .optional::<crate::queries::Version>((agreement, number))
                    .await?;
                let version = version.ok_or(Fault::Damaged("agreement"))?;
                let until = tx
                    .optional::<NewerFrom>((agreement, number))
                    .await?
                    .map(|r| r.0);
                Ok::<_, Fault>(Open {
                    id,
                    seq_from,
                    party,
                    version,
                    until,
                })
            })
        })
        .await
    }

    /// Reads what the cut-off is made of and checks that it is what was asked for.
    async fn see(&self, open: &Open, money: &str) -> Result<Seen, Fault> {
        let account = open.party.1.as_str();
        let bound = self.bound(money, open.version.1).await?;
        let until = [open.until, bound.map(At::unix_millis)];
        let until = until.into_iter().flatten().min();
        let statement = self.outside.lines(account, open.seq_from, until).await;
        let statement = statement.map_err(|_| down())?;
        let mut before = open.seq_from.saturating_sub(1);
        for line in &statement.lines {
            let young = until.is_some_and(|until| line.posted_at.unix_millis() >= until);
            if line.seq <= before || young {
                return Err(down());
            }
            before = line.seq;
        }
        if statement.account_id != account || statement.currency != money {
            return Err(down());
        }
        let balances = self.outside.balances(&open.party.0, money).await;
        let balances = balances.map_err(|_| down())?;
        if balances.debt < 0 || balances.reserve < 0 {
            return Err(down());
        }
        let terms = self.outside.terms(money).await.ok_or_else(down)?;
        Ok(Seen {
            statement,
            balances,
            terms,
            bound,
        })
    }

    /// What a payout at once would pay and cost. Changes only that an open batch exists.
    pub(crate) async fn preview(
        &self,
        ctx: &mut Context,
        counterparty: &str,
        money: &str,
    ) -> Result<Preview, Fault> {
        let open = self.open(ctx, counterparty, money).await?;
        let seen = self.see(&open, money).await?;
        let sums = calc::sums(&seen.statement.lines)?;
        let open = &open;
        let (seen, sums) = (&seen, &sums);
        let figures = ctx
            .transaction_boxed(cause("settlement.Preview"), |tx| {
                Box::pin(async move {
                    let carried = tx.optional::<CarriedWaiting>((counterparty, money)).await?;
                    let carried = carried.map_or(0, |r| r.0);
                    let reserve = reserve(tx, counterparty, money, seen).await?;
                    figures(open, seen, sums, carried, &reserve, money)
                })
            })
            .await?;
        let (kept, above) = calc::float(figures.available, open.version.9)?;
        let charge = self.outside.charge(counterparty, money, above).await;
        let charge = charge.ok_or_else(down)?;
        let (payout, charge, _) =
            calc::result(sub(figures.available, kept)?, charge, open.version.2)?;
        Ok(Preview { payout, charge })
    }

    /// Closes the open batch and returns its ID; `None` if somebody else has closed it in the
    /// meantime, or if it has to wait for a payout whose lines are not yet known.
    pub(crate) async fn close(
        &self,
        ctx: &mut Context,
        counterparty: &str,
        money: &str,
        kind: SettlementBatchKind,
        instant: Option<&Instant>,
    ) -> Result<Option<String>, Fault> {
        let open = self.open(ctx, counterparty, money).await?;
        self.stops.point()?;
        let seen = self.see(&open, money).await?;
        self.stops.point()?;
        let next = kit_ids::SettlementBatchId::new(&*self.clock, &*self.random).to_string();
        let (open, seen, next) = (&open, &seen, next.as_str());
        let this = self;
        let closed = ctx.transaction_boxed(cause("settlement.Close"), |tx| {
            Box::pin(async move {
                let found = tx
                    .optional::<LockCounterparty>((counterparty, money))
                    .await?;
                let found: Party = found.ok_or_else(not_found)?;
                let now = tx.optional::<OpenBatch>((counterparty, money)).await?;
                if now.is_none_or(|r| r.0 != open.id) {
                    return Ok(None);
                }
                let closing = Closing {
                    open,
                    seen,
                    counterparty,
                    money,
                    kind,
                    instant,
                };
                if !this.store(tx, &closing, &found).await? {
                    return Ok(None);
                }
                this.stops.point()?;
                let closed = (Some(open.version.0), seen.bound.map(At::unix_millis));
                open_next(tx, next, (counterparty, money), &found, closed).await?;
                this.stops.point()?;
                Ok::<_, Fault>(Some(open.id.clone()))
            })
        });
        let closed = closed.await?;
        self.stops.point()?;
        Ok(closed)
    }
}

pub(crate) struct Closing<'a> {
    pub(crate) open: &'a Open,
    pub(crate) seen: &'a Seen,
    pub(crate) counterparty: &'a str,
    pub(crate) money: &'a str,
    pub(crate) kind: SettlementBatchKind,
    pub(crate) instant: Option<&'a Instant>,
}

/// The batch after one of version `closed` takes the version that came into force next, and
/// the first batch takes the first one: no version is left out. While the cut has not reached
/// the start of the next version, lines of the old one wait, and it stays (`STL-001`).
pub(crate) async fn open_next(
    tx: &mut Tx<'_>,
    id: &str,
    (counterparty, money): (&str, &str),
    party: &Party,
    (closed, bound): (Option<i32>, Option<i64>),
) -> Result<(), Fault> {
    let after = closed.unwrap_or(0);
    let next = tx
        .optional::<NextVersion>((party.2.as_str(), after))
        .await?;
    let version = next
        .filter(|row| bound.is_none_or(|bound| bound >= row.1))
        .map(|row| row.0)
        .or(closed)
        .ok_or(Fault::Own(SettlementError::AgreementInvalid))?;
    let done = tx
        .run::<InsertOpen>((id, counterparty, money, version))
        .await?;
    if done == 1 {
        Ok(())
    } else {
        Err(Fault::Damaged("batch"))
    }
}

/// The parts of the reserve: what chargebacks have used is taken from the oldest, and what is
/// due is released.
pub(crate) async fn reserve(
    tx: &mut Tx<'_>,
    counterparty: &str,
    money: &str,
    seen: &Seen,
) -> Result<Reserve, Fault> {
    let today = seen.terms.business_date.as_str();
    let items = tx.all::<ReserveOpen>((counterparty, money, today)).await?;
    let mut held = 0_i64;
    for item in &items {
        held = add(held, sub(item.1, item.2)?)?;
    }
    let mut missing = sub(held, seen.balances.reserve)?.max(0);
    let mut found = Reserve {
        updates: Vec::new(),
        released: 0,
        left: 0,
    };
    for (batch, amount, used, due) in items {
        let take = missing.min(sub(amount, used)?);
        missing = sub(missing, take)?;
        let used = add(used, take)?;
        let rest = sub(amount, used)?;
        if due {
            found.released = add(found.released, rest)?;
        } else {
            found.left = add(found.left, rest)?;
        }
        found
            .updates
            .push(json!({"batch": batch, "used": used, "released": due}));
    }
    Ok(found)
}

pub(crate) fn figures(
    open: &Open,
    seen: &Seen,
    sums: &Sums,
    carried: i64,
    reserve: &Reserve,
    money: &str,
) -> Result<Figures, Fault> {
    let share = Ppm::new(open.version.3).map_err(|_| Fault::Damaged("share"))?;
    let inputs = Inputs {
        carried_in: carried,
        released: reserve.released,
        reserve_left: reserve.left,
        debt: seen.balances.debt,
        share,
        reserve_max: open.version.5,
    };
    calc::figures(sums, inputs, currency(money)?)
}

impl<O: Outside> SettlementModule<O> {
    /// A payout at once is made only as it was confirmed (`STL-027`), and no more often a day
    /// than the settings allow (`STL-028`); both are checked under the lock.
    pub(crate) async fn confirmed(
        &self,
        tx: &mut Tx<'_>,
        closing: &Closing<'_>,
        confirmed: &Instant,
        (payout, charge, agrees): (i64, i64, bool),
    ) -> Result<(), Fault> {
        let today = closing.seen.terms.business_date.as_str();
        let pair = (closing.counterparty, closing.money, 0_i64, today);
        let (.., used) = tx
            .optional::<History>(pair)
            .await?
            .ok_or(Fault::Damaged("history"))?;
        if used >= i64::from(closing.seen.terms.instant_per_day) {
            return Err(SettlementError::InstantNotOffered.into());
        }
        if !agrees {
            return Err(SettlementError::BatchHeld.into());
        }
        if payout == 0 {
            return Err(SettlementError::NothingToPay.into());
        }
        if (payout, charge) != (confirmed.amount, confirmed.charge) {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        let key = (confirmed.caller.as_str(), confirmed.key.as_str());
        let row = (
            key.0,
            key.1,
            confirmed.content.as_str(),
            closing.open.id.as_str(),
        );
        tx.run::<SetRequest>(row).await?;
        Ok(())
    }

    pub(crate) async fn warnings(
        &self,
        tx: &mut Tx<'_>,
        closing: &Closing<'_>,
        sums: &Sums,
        payout: i64,
    ) -> Result<Vec<&'static str>, Fault> {
        let terms = &closing.seen.terms;
        let last = i64::from(terms.average_of);
        let keys = (
            closing.counterparty,
            closing.money,
            last,
            terms.business_date.as_str(),
        );
        let (paid, average, _) = tx
            .optional::<History>(keys)
            .await?
            .ok_or(Fault::Damaged("history"))?;
        let history = (paid, average);
        Ok(calc::warnings(
            sums,
            payout,
            history,
            terms.average_factor,
            terms.refund_share,
        ))
    }

    /// The rule of §4.4: carried, held or approved without a person.
    pub(crate) async fn decide(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        suspended: bool,
    ) -> Result<(), Fault> {
        let found = stored(tx, id).await?.ok_or(Fault::Damaged("batch"))?;
        let batch = found.batch;
        let differs = batch.payout.minor_units() == 0 && self.is_differing(tx, id).await?;
        let event = SettlementEvent::BatchClosed(SettlementBatchClosed {
            batch_id: batch.id,
            kind: batch.kind,
            counterparty: batch.counterparty.clone(),
            party_id: batch.party_id,
            currency: batch.currency,
            period_from: found
                .period_from
                .as_deref()
                .and_then(|t| kit_ids::Instant::parse(t).ok()),
            period_to: batch.cut_at.ok_or(Fault::Damaged("batch"))?,
            gross: batch.gross,
            fees: batch.fees,
            taxes: batch.taxes,
            refunds: batch.refunds,
            chargebacks: batch.chargebacks,
            payout: batch.payout,
            carried_out: batch.carried_out,
        });
        publish(tx, id, &event).await?;
        let why = if differs {
            tx.run::<OpenException>((id,)).await?;
            Some("batch_differs")
        } else if batch.payout.minor_units() == 0 {
            tx.run::<Carry>((id,)).await?;
            return Ok(());
        } else if suspended {
            Some("suspended")
        } else if !batch.warnings.is_empty() {
            batch.warnings.first().map(kit_contract::Code::as_str)
        } else if batch.payout.minor_units() > found.money_step.unwrap_or(0) {
            Some("above_step")
        } else {
            None
        };
        if let Some(why) = why {
            hold(tx, id, why).await?;
        } else {
            tx.run::<Decide>((id, "approved")).await?;
        }
        Ok(())
    }

    async fn is_differing(&self, tx: &mut Tx<'_>, id: &str) -> Result<bool, Fault> {
        Ok(tx.optional::<Differs>((id,)).await?.is_some_and(|r| r.0))
    }
}

pub(crate) async fn insert_lines(
    tx: &mut Tx<'_>,
    id: &str,
    account: &str,
    closing: &Closing<'_>,
) -> Result<(), Fault> {
    let rows: Vec<Value> = closing
        .seen
        .statement
        .lines
        .iter()
        .map(|l| {
            json!({"seq": l.seq, "movement": l.movement_id, "relates": l.relates_to,
                "kind": l.kind.code(), "reference": l.reference,
                "order_reference": l.order_reference, "shop": l.shop_id, "gross": l.gross,
                "posted": l.posted_at.unix_millis(),
                "fee": l.fee, "tax": l.tax, "net": l.net, "commission": l.commission})
        })
        .collect();
    let rows = Value::Array(rows).to_string();
    tx.run::<InsertLines>((id, account, rows.as_str())).await?;
    Ok(())
}

pub(crate) async fn keep_reserve(
    tx: &mut Tx<'_>,
    closing: &Closing<'_>,
    reserve: &Reserve,
    keep: i64,
) -> Result<(), Fault> {
    let id = closing.open.id.as_str();
    let updates = Value::Array(reserve.updates.clone()).to_string();
    tx.run::<ReserveUpdate>((id, updates.as_str())).await?;
    if keep > 0 {
        let today = closing.seen.terms.business_date.as_str();
        let days = closing.open.version.4;
        let row = (id, closing.counterparty, closing.money, keep, today, days);
        tx.run::<ReserveInsert>(row).await?;
    }
    Ok(())
}
