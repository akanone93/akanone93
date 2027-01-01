// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the books say about the payments that crossed the border of the cell, for a comparison
//! outside the running system (`cell.compare`, recovery §6). It only reads.

use kit_db::Context;
use kit_ids::Instant;
use kit_money::{Currency, Money};

use crate::fault::Fault;
use crate::queries::CrossedPage;

/// How a payment stands in the books.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossedState {
    /// Nobody knows yet whether it was carried out.
    Unknown,
    /// Carried out.
    Completed,
    /// Not carried out.
    Failed,
}

/// One payment that left or came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crossed {
    /// The movement.
    pub movement_id: String,
    /// Whether money left.
    pub left: bool,
    /// The amount that a statement should show.
    pub amount: Money,
    /// Every name under which a statement can show it, alone or as a part of a sum.
    pub names: Vec<String>,
    /// How it stands.
    pub state: CrossedState,
    /// Whether the whole time in which it could be carried out lies between the two moments.
    pub covered: bool,
}

/// Every payment of one outside system, or nothing if the database did not give all of them.
pub async fn crossed(
    context: &mut Context,
    source: &str,
    from: Instant,
    until: Instant,
) -> Option<Vec<Crossed>> {
    all(context, source, from, until).await.ok()
}

async fn all(
    context: &mut Context,
    source: &str,
    from: Instant,
    until: Instant,
) -> Result<Vec<Crossed>, Fault> {
    let (from, until) = (from.to_string(), until.to_string());
    let (mut movement, mut side) = (String::new(), String::new());
    let mut found = Vec::new();
    loop {
        let rows = context
            .read_boxed::<_, Fault, _>(|rx| {
                let after = (movement.clone(), side.clone());
                let (source, from, until) = (source.to_owned(), from.clone(), until.clone());
                Box::pin(async move {
                    let asked = (&*source, &*after.0, &*after.1, &*from, &*until);
                    Ok(rx.all::<CrossedPage>(asked).await?)
                })
            })
            .await?;
        let Some((last, its_side, ..)) = rows.last() else {
            return Ok(found);
        };
        (movement, side) = (last.clone(), its_side.clone());
        for (movement_id, side, units, currency, names, state, covered) in rows {
            let damaged = || Fault::Damaged("crossing");
            let currency = Currency::parse(&currency).map_err(|_| damaged())?;
            found.push(Crossed {
                movement_id,
                left: side == "debit",
                amount: Money::new(currency, units),
                names: serde_json::from_str(&names).map_err(|_| damaged())?,
                state: match state.as_str() {
                    "completed" => CrossedState::Completed,
                    "failed" => CrossedState::Failed,
                    _ => CrossedState::Unknown,
                },
                covered,
            });
        }
    }
}
