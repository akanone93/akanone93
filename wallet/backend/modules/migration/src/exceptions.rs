// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The items of `migration_exceptions` (MIG-021, MIG-025, MIG-044, MIG-045). An item is
//! written with its reason in one transaction and delivered to the queue afterwards.

use kit_contract::shared::queue::{QueueItem, QueueKind, QueuePriority};
use kit_contract::{Code, EntityRef};
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::common::{run_id, uuid_text};
use crate::fault::{DAMAGED, Fault};
use crate::matching::attributes;
use crate::module::MigrationModule;
use crate::ports::Candidate;
use crate::queries::{MarkSent, RaiseItems, UnsentItems};
use crate::sheet::Line;

pub(crate) struct Item {
    pub(crate) id: String,
    reason: &'static str,
}

/// The name of an item: a letter and a UUID, which the queue takes as a code.
fn name(kind: char, id: RowId) -> Result<String, Fault> {
    Ok(format!("{kind}:{}", uuid_text(id)?.as_str()))
}

/// The item of an open match.
pub(crate) fn match_item(id: RowId) -> Result<String, Fault> {
    name('m', id)
}

impl Item {
    pub(crate) fn of_match(id: RowId, candidates: &[Candidate]) -> Result<Self, Fault> {
        let held = attributes(candidates).contains(&"telephone_held");
        Ok(Self {
            id: match_item(id)?,
            reason: if held { "telephone_held" } else { "weak_match" },
        })
    }

    /// The money of the run that account 1200 still holds.
    pub(crate) fn rest(run: RowId) -> Result<Self, Fault> {
        Ok(Self {
            id: name('r', run)?,
            reason: "money_in_transit",
        })
    }
}

pub(crate) async fn raise(
    tx: &mut Tx<'_>,
    run: RowId,
    generation: i32,
    items: Vec<Item>,
) -> Result<(), Fault> {
    if items.is_empty() {
        return Ok(());
    }
    let rows: Vec<Value> = items
        .iter()
        .map(|item| json!({"id": item.id, "reason": item.reason}))
        .collect();
    let rows = Value::from(rows).to_string();
    tx.run::<RaiseItems>((run, generation, &rows)).await?;
    Ok(())
}

impl MigrationModule {
    /// MIG-045: a balance that is negative or not known is an exception of its own.
    pub(crate) fn unbalanced(&self, run: RowId, generation: i32, lines: &[Line]) -> Vec<Item> {
        let money = ["opening_balance", "float"];
        lines
            .iter()
            .filter(|l| l.number > 0 && money.contains(&l.object_type))
            .filter_map(|line| {
                let reason = line.wrong.iter().find_map(|(field, reason)| {
                    let amount = ["available", "held", "amount"].contains(field);
                    match *reason {
                        "negative_balance" => Some("negative_balance"),
                        _ if amount => Some("unknown_balance"),
                        _ => None,
                    }
                })?;
                let place = format!("{run:?}:{generation}:{}:{}", line.step, line.number);
                let mark = self.keys.mark("exception", &[place.as_bytes()]);
                let id = RowId::new(*mark.first_chunk::<16>()?);
                Some(Item {
                    id: name('l', id).ok()?,
                    reason,
                })
            })
            .collect()
    }

    /// Delivers what the queue has not taken yet. What it does not take stays.
    pub(crate) async fn deliver_items(&self, ctx: &mut Context) -> Result<(), Fault> {
        let items = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<UnsentItems>(()).await?) })
            })
            .await?;
        for (id, run, reason, withdrawn) in items {
            let taken = if withdrawn {
                self.ports.desk.withdraw(&id).await
            } else {
                self.ports.desk.put(&queue_item(&id, run, &reason)?).await
            };
            if taken.is_err() {
                continue;
            }
            let id = &id;
            let boundary = Boundary::new("migration.DeliverItems", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            ctx.transaction_boxed(Cause::operation("migration.Deliver"), |tx| {
                Box::pin(async move {
                    tx.run::<MarkSent>((id, withdrawn)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}

fn queue_item(id: &str, run: RowId, reason: &str) -> Result<QueueItem, Fault> {
    let money = ["money_in_transit", "negative_balance", "unknown_balance"];
    Ok(QueueItem {
        id: Code::parse(id).map_err(|_| DAMAGED)?,
        kind: QueueKind::MigrationExceptions,
        subject_id: EntityRef::parse(&run_id(run)?.to_string()).map_err(|_| DAMAGED)?,
        party_id: None,
        priority: if money.contains(&reason) {
            QueuePriority::High
        } else {
            QueuePriority::Normal
        },
        deadline_at: None,
        reason_code: Code::parse(reason).map_err(|_| DAMAGED)?,
    })
}
