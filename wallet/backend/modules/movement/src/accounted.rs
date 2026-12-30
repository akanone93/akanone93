// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Nothing is lost from sight: the daily check of movements that are neither final nor in a
//! staff queue (MOV-063), and what of a party is not final (MOV-094).

use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId};

use crate::engine::{Engine, Fault, row};
use crate::queries::{Obligations, RaiseAlert, Unaccounted};

/// A movement that is not final, and the place of the next page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Open {
    /// The movement.
    pub movement: MovementId,
    /// When it was created, in milliseconds.
    pub created_ms: i64,
}

fn opened(found: Vec<(RowId, i64)>) -> Result<Vec<Open>, Fault> {
    let open = |(id, created_ms): (RowId, i64)| {
        let movement =
            MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"))?;
        Ok(Open {
            movement,
            created_ms,
        })
    };
    found.into_iter().map(open).collect()
}

fn place(after: Option<Open>) -> (i64, RowId) {
    after.map_or((i64::MIN, row([0; 16])), |last| {
        (last.created_ms, row(last.movement.to_bytes()))
    })
}

impl Engine {
    /// The daily check: the movements made up to `before_ms` that are neither final nor in
    /// a staff queue (held, or of unknown outcome), the oldest first, after `after`. Each
    /// raises the alarm `stranded`, in one transaction with its listing.
    ///
    /// # Errors
    /// A failure of the database; then nothing of the page is reported as seen.
    pub async fn unaccounted(
        &self,
        ctx: &mut Context,
        before_ms: i64,
        after: Option<Open>,
        page: u16,
    ) -> Result<Vec<Open>, Fault> {
        let (created, id) = place(after);
        let asked = (i64::from(page.max(1)), created, id, before_ms);
        let now = self.now();
        self.boundaries.step_boundary(Boundary::new(
            "movement.DailyCheck",
            "unaccounted",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("movement.DailyCheck"), |tx| {
            Box::pin(async move {
                let listed = opened(tx.all::<Unaccounted>(asked).await?)?;
                // At most one page of writes, in the order of the page.
                for one in &listed {
                    let id = row(one.movement.to_bytes());
                    tx.optional::<RaiseAlert>((id, "stranded", now)).await?;
                }
                Ok::<_, Fault>(listed)
            })
        })
        .await
    }

    /// The movements of a party, paying or receiving, that are not final (MOV-094). What
    /// the party owes stands with them in the answer of the `ClosureParticipant`.
    ///
    /// # Errors
    /// A failure of the database.
    pub async fn obligations(
        &self,
        ctx: &mut Context,
        party: PartyId,
        after: Option<Open>,
        page: u16,
    ) -> Result<Vec<Open>, Fault> {
        let (created, id) = place(after);
        let asked = (i64::from(page.max(1)), party.to_string(), created, id);
        let found = ctx
            .read_boxed(|rx| Box::pin(rx.all::<Obligations>(asked.clone())))
            .await?;
        opened(found)
    }
}
