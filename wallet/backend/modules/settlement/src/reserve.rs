// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The reserve of a counterparty (settlement.md 4.3): parts that are kept and released.

use kit_db::Tx;
use serde_json::{Value, json};

use crate::calc::{add, sub};
use crate::close::{Closing, Seen};
use crate::fault::Fault;
use crate::queries::{ReserveInsert, ReserveOpen, ReserveUpdate};

pub(crate) struct Reserve {
    pub(crate) updates: Vec<Value>,
    pub(crate) released: i64,
    pub(crate) left: i64,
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
