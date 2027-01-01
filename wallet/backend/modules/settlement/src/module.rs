// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module over its database: what every part of it uses.

use std::sync::Arc;

use kit_contract::{Code, Wire};
use kit_db::{Cause, Context, Tx};
use kit_flow::Boundaries;
use kit_ids::{Clock, Random};
use kit_money::{Currency, Money};

use crate::crash::Stops;
use crate::fault::Fault;
use crate::ports::Outside;
use crate::queries::{Batch, Hold};
use crate::{SettlementBatch, SettlementBatchHeld, SettlementEvent, Storage};

/// The rows of a reading query, outside a transaction of the caller. The parameters are copied.
macro_rules! rows {
    ($ctx:expr, $query:ty, $params:expr) => {{
        let params = $params;
        $ctx.read_boxed(move |tx| {
            Box::pin(async move {
                tx.all::<$query>(params)
                    .await
                    .map_err($crate::fault::Fault::from)
            })
        })
        .await
    }};
}
pub(crate) use rows;

kit_events::published!(SettlementEvent: source = "settlement", module = Storage, subscribers = [
    "messages" => [
        "settlement.batchPaid.v1",
        "settlement.batchFailed.v1",
        "settlement.payoutAccountChanged.v1",
    ],
]);

/// The module over its database and the parts around it.
pub struct SettlementModule<O> {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) outside: Arc<O>,
    pub(crate) stops: Stops,
    pub(crate) boundaries: Boundaries,
}

impl<O> Clone for SettlementModule<O> {
    fn clone(&self) -> Self {
        Self {
            clock: Arc::clone(&self.clock),
            random: Arc::clone(&self.random),
            outside: Arc::clone(&self.outside),
            stops: self.stops.clone(),
            boundaries: self.boundaries.clone(),
        }
    }
}

impl<O> core::fmt::Debug for SettlementModule<O> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("SettlementModule")
    }
}

/// A batch as it is stored, with what the interface does not show.
#[derive(Debug, Clone)]
pub(crate) struct Stored {
    pub(crate) batch: SettlementBatch,
    pub(crate) decided_by: Option<String>,
    pub(crate) pay_to: Option<String>,
    pub(crate) destination_id: Option<String>,
    pub(crate) money_step: Option<i64>,
    pub(crate) period_from: Option<String>,
}

pub(crate) fn read<T: Wire>(json: &str) -> Result<T, Fault> {
    let value = serde_json::from_str(json).map_err(|_| Fault::Damaged("row"))?;
    T::accept(value).map_err(|_| Fault::Damaged("row"))
}

pub(crate) fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

/// A code of another part, or `unknown`: no free text gets into an event.
pub(crate) fn reason(text: &str) -> Result<Code, Fault> {
    Code::parse(text).or_else(|_| code("unknown"))
}

pub(crate) fn currency(text: &str) -> Result<Currency, Fault> {
    Currency::parse(text).map_err(|_| Fault::Damaged("currency"))
}

pub(crate) fn money(batch: &SettlementBatch, units: i64) -> Money {
    Money::new(batch.currency, units)
}

pub(crate) const fn cause(name: &'static str) -> Cause {
    Cause::operation(name)
}

/// The batch with this ID, inside a transaction.
pub(crate) async fn stored(tx: &mut Tx<'_>, id: &str) -> Result<Option<Stored>, Fault> {
    let Some(row) = tx.optional::<Batch>((id,)).await? else {
        return Ok(None);
    };
    Ok(Some(Stored {
        batch: read(&row.0)?,
        decided_by: row.1,
        pay_to: row.2,
        destination_id: row.3,
        money_step: row.4,
        period_from: row.5,
    }))
}

/// The same, outside a transaction of the caller.
pub(crate) async fn load(ctx: &mut Context, id: &str) -> Result<Option<Stored>, Fault> {
    let Some(row) = rows!(ctx, Batch, (id,))?.pop() else {
        return Ok(None);
    };
    Ok(Some(Stored {
        batch: read(&row.0)?,
        decided_by: row.1,
        pay_to: row.2,
        destination_id: row.3,
        money_step: row.4,
        period_from: row.5,
    }))
}

pub(crate) async fn publish(
    tx: &mut Tx<'_>,
    subject: &str,
    event: &SettlementEvent,
) -> Result<(), Fault> {
    kit_events::write(tx, subject, event).await?;
    Ok(())
}

/// Stops a closed or approved batch and tells it. Nothing happens to any other.
pub(crate) async fn hold(tx: &mut Tx<'_>, id: &str, why: &str) -> Result<bool, Fault> {
    if tx.run::<Hold>((id, why)).await? == 0 {
        return Ok(false);
    }
    told_held(tx, id, why).await?;
    Ok(true)
}

pub(crate) async fn told_held(tx: &mut Tx<'_>, id: &str, why: &str) -> Result<(), Fault> {
    let held = stored(tx, id).await?.ok_or(Fault::Damaged("batch"))?.batch;
    let event = SettlementEvent::BatchHeld(SettlementBatchHeld {
        batch_id: held.id,
        counterparty: held.counterparty,
        party_id: held.party_id,
        reason_code: reason(why)?,
    });
    publish(tx, id, &event).await
}

impl<O: Outside> SettlementModule<O> {
    /// The module with its clock, its random values and the parts around it.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>, random: Arc<dyn Random>, outside: Arc<O>) -> Self {
        Self {
            clock,
            random,
            outside,
            stops: Stops::default(),
            boundaries: Boundaries::default(),
        }
    }

    /// Tells this register of each step boundary from now on.
    #[must_use]
    pub fn watched_by(mut self, boundaries: Boundaries) -> Self {
        self.boundaries = boundaries;
        self
    }
}
