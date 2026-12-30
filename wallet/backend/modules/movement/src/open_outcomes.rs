// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What stays open for people: a result that contradicts the stored one (MOV-026), which
//! `settlement` takes as an exception, and the queue of unknown outcomes (MOV-025).

use kit_db::{Cause, Context, RowId, Work};
use kit_flow::{Boundary, Moment};
use kit_ids::MovementId;
use kit_money::{Currency, Money};

use crate::engine::{Fault, row};
use crate::queries::{Excepted, Unexcepted, UnknownQueue};
use crate::sending::JOB;
use crate::{Engine, NoAnswer};

/// An answer of an external system against the stored result of a movement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contradiction {
    /// The movement.
    pub movement: MovementId,
    /// The connector that says it.
    pub connector: String,
    /// What it says now.
    pub carried_out: bool,
    /// The hash of its signed statement.
    pub proof: [u8; 32],
    /// What was to arrive.
    pub amount: Money,
    /// When it was heard, in milliseconds.
    pub at_ms: i64,
}

/// The reconciliation exceptions of `settlement`.
pub trait Exceptions: Send + Sync {
    /// Opens the exception of this movement and alerts staff. It opens one for each movement,
    /// however often it is offered.
    fn open<'a>(&'a self, contradiction: &'a Contradiction) -> Work<'a, (), NoAnswer>;
}

/// A movement in the queue of unknown outcomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unknown {
    /// The movement.
    pub movement: MovementId,
    /// When it entered the queue, in milliseconds.
    pub since_ms: i64,
    /// When it was created, in milliseconds; with its ID the place of the next page.
    pub created_ms: i64,
}

fn movement_id(id: RowId) -> Result<MovementId, Fault> {
    MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"))
}

impl Engine {
    /// The movements whose outcome is still unknown after `movement.unknownAlertAge`, the
    /// oldest first, after `after`. No operation shows it yet.
    ///
    /// # Errors
    /// A failure of the database.
    pub async fn unknown_queue(
        &self,
        ctx: &mut Context,
        after: Option<Unknown>,
        page: u16,
    ) -> Result<Vec<Unknown>, Fault> {
        let (created, id) = after.map_or((i64::MIN, row([0; 16])), |last| {
            (last.created_ms, row(last.movement.to_bytes()))
        });
        let asked = (i64::from(page.max(1)), created, id);
        let listed = ctx
            .read_boxed(|rx| Box::pin(rx.all::<UnknownQueue>(asked)))
            .await?;
        listed
            .into_iter()
            .map(|(id, since_ms, created_ms)| {
                Ok(Unknown {
                    movement: movement_id(id)?,
                    since_ms,
                    created_ms,
                })
            })
            .collect()
    }

    /// Offers every contradiction without an exception; what is not taken is offered again.
    pub(crate) async fn tell_exceptions(&self, ctx: &mut Context, page: u16) -> Result<(), Fault> {
        let Some(exceptions) = &self.exceptions else {
            return Ok(());
        };
        let mut after = row([0; 16]);
        loop {
            let asked = (after, i64::from(page.max(1)));
            let open = ctx
                .read_boxed(|rx| Box::pin(rx.all::<Unexcepted>(asked)))
                .await?;
            let Some(last) = open.last() else {
                return Ok(());
            };
            after = last.0;
            for (id, connector, carried_out, proof, currency, units, at_ms) in open {
                let currency = Currency::parse(&currency);
                let currency = currency.map_err(|_| Fault::Damaged("currency"))?;
                let offered = Contradiction {
                    movement: movement_id(id)?,
                    connector,
                    carried_out,
                    proof: *proof.as_bytes(),
                    amount: Money::new(currency, units),
                    at_ms,
                };
                if exceptions.open(&offered).await.is_ok() {
                    self.boundaries.step_boundary(Boundary::new(
                        JOB,
                        "tell_exceptions",
                        Moment::BeforeChange,
                    ));
                    ctx.transaction_boxed(Cause::job(JOB), |tx| {
                        Box::pin(async move {
                            tx.optional::<Excepted>((id,)).await?;
                            Ok::<_, Fault>(())
                        })
                    })
                    .await?;
                }
            }
        }
    }
}
