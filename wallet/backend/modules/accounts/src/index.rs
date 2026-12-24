// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What goes into the history index: items of events and sources, repair and take-over.

use std::collections::BTreeSet;

use kit_contract::{Code, Refusal};
use kit_db::{Cause, Context, RowId, Tx};
use kit_events::write;
use kit_ids::{BankAccountId, Instant, MovementId};
use kit_money::{Currency, Money};
use serde_json::{Map, Value, json};

use crate::fault::Fault;
use crate::history::{DAY, direction_of, movement_of, state_of, uuid_of};
use crate::queries::{
    Categorise, CompleteTo, OlderReady, OlderTried, PartiesOfRef, SeeEntries, WaitingOlder,
};
use crate::seal::hex;
use crate::sources::{History, Item, Running, Target, next_answer, within};
use crate::store::{Row, uuid_text};
use crate::view::code;
use crate::{
    AccountEntryAdded, AccountEntryState, AccountError, AccountEvent, AccountImportedEntry,
    AccountKind, AccountModule, ImportEntriesRequest, ImportEntriesResponse,
};

/// An item as the database takes it in.
fn item_value(item: &Item) -> Value {
    let booked = item.booked_at.or_else(|| {
        let settled = !matches!(
            item.state,
            AccountEntryState::Pending | AccountEntryState::Failed
        );
        settled.then_some(item.created_at)
    });
    let text = |value: &Option<Code>| value.as_ref().map(ToString::to_string);
    json!({"source_ref": item.source_ref,
        "movement_id": item.movement_id.map(|m| m.to_string()),
        "network_ref": item.network_ref, "direction": item.direction.code(),
        "amount": item.amount.minor_units(), "currency": item.amount.currency().code(),
        "fee": item.fee.map(Money::minor_units), "tax": item.tax.map(Money::minor_units),
        "state": item.state.code(), "type": item.r#type.to_string(),
        "counterparty_ref": item.counterparty_ref.as_ref().map(ToString::to_string),
        "merchant_category": text(&item.merchant_category),
        "biller_kind": text(&item.biller_kind), "label_key": text(&item.label_key),
        "booked_at": booked.map(Instant::unix_millis),
        "created_at": item.created_at.unix_millis()})
}

/// An amount that the index takes: not below zero, fee and tax in the same currency.
fn sound(item: &Item) -> bool {
    let currency = item.amount.currency();
    [Some(item.amount), item.fee, item.tax]
        .into_iter()
        .flatten()
        .all(|m| m.currency() == currency && m.minor_units() >= 0)
}

impl AccountModule {
    fn new_entry_id(&self) -> String {
        uuid_text(BankAccountId::new(&*self.clock, &*self.random).to_bytes())
    }

    /// Takes items into every link of the thing and tells of the new and changed ones.
    async fn take_in(
        &self,
        tx: &mut Tx<'_>,
        kind: AccountKind,
        stored: &str,
        items: &[Item],
        source_system: Option<&str>,
    ) -> Result<BTreeSet<String>, Fault> {
        let parties = tx.all::<PartiesOfRef>((kind.code(), stored)).await?;
        let mut values = Vec::new();
        for item in items.iter().filter(|item| sound(item)) {
            let mut value = item_value(item);
            let object = value.as_object_mut().ok_or(Fault::Damaged("item"))?;
            object.insert("id".into(), json!(self.new_entry_id()));
            object.insert("source_system".into(), json!(source_system));
            if let Some(name) = &item.payee_name {
                let place = format!("payee:{}", item.source_ref);
                object.insert("payee".into(), json!(hex(&self.keys.seal(&place, name)?)));
                let terms: Map<String, Value> = parties
                    .iter()
                    .map(|(p,)| (p.clone(), json!(self.terms(p, name, false))))
                    .collect();
                object.insert("terms".into(), Value::Object(terms));
            }
            values.push(value);
        }
        let values = Value::Array(values).to_string();
        let (told,) = tx
            .optional::<SeeEntries>((kind.code(), stored, &values))
            .await?
            .ok_or(Fault::Damaged("entries"))?;
        let told: Vec<Value> =
            serde_json::from_str(&told).map_err(|_| Fault::Damaged("entries"))?;
        let mut refs = BTreeSet::new();
        for one in told {
            let row = Row::read(&one.to_string())?;
            refs.insert(row.text("source_ref")?.to_owned());
            // History taken over is no news: nobody is told of it as of a payment.
            if source_system.is_some() {
                continue;
            }
            let link = row.entity("link")?;
            let event = AccountEntryAdded {
                link_id: link.clone(),
                entry_id: uuid_of(row.text("entry")?)?,
                movement_id: movement_of(&row)?,
                direction: direction_of(row.text("direction")?)?,
                amount: row.money("amount")?.ok_or(Fault::Damaged("amount"))?,
                r#type: code(row.text("type")?)?,
                state: state_of(row.text("state")?)?,
            };
            write(tx, link, &AccountEvent::EntryAdded(event)).await?;
        }
        Ok(refs)
    }

    /// Movements and core entries as events deliver them: again and out of order is harmless.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn seen(
        &self,
        tx: &mut Tx<'_>,
        kind: AccountKind,
        reference: &str,
        items: &[Item],
    ) -> Result<(), Refusal<AccountError>> {
        let stored = self.stored_ref(kind, reference);
        self.take_in(tx, kind, &stored, items, None).await?;
        Ok(())
    }

    /// The category of a movement, as `insights` delivers it.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn categorised(
        &self,
        tx: &mut Tx<'_>,
        movement: MovementId,
        category: &Code,
    ) -> Result<(), Refusal<AccountError>> {
        let (movement, category) = (movement.to_string(), category.to_string());
        tx.run::<Categorise>((&movement, &category))
            .await
            .map_err(Fault::from)?;
        Ok(())
    }

    /// Reads a source and writes what it knows; the time up to which the index is complete.
    pub(crate) async fn repair(
        &self,
        ctx: &mut Context,
        link: &Row,
        since: Option<Instant>,
    ) -> Result<Instant, Fault> {
        let reference = self.reference(link)?;
        let target = Target {
            kind: link.kind()?,
            reference: &reference,
        };
        let wait = self.sources.settings().source_wait;
        let history = within(wait, self.sources.history(target, since)).await;
        let history = history.map_err(|_| Fault::down())?;
        self.write_history(ctx, link, history, None).await
    }

    /// Writes what a source answered for a link. An answer is whole if every item of it is one
    /// that the index takes; only a whole one moves the time of completeness. For an older
    /// period that was asked for, `older` is the time before which it lies: a whole answer that
    /// reaches it makes the period ready, any other leaves it waiting.
    async fn write_history(
        &self,
        ctx: &mut Context,
        link: &Row,
        history: History,
        older: Option<Instant>,
    ) -> Result<Instant, Fault> {
        let History { items, complete_to } = history;
        let complete_to = complete_to.min(self.clock.now());
        let currency = link.currency()?;
        let before = link.instant("complete_to");
        let before = before.ok_or(Fault::Damaged("complete_to"))?;
        let whole = items
            .iter()
            .all(|item| sound(item) && item.amount.currency() == currency);
        let kind = link.kind()?;
        let row = link.id("row")?;
        let stored = link.text("ref")?.to_owned();
        ctx.transaction_boxed::<_, Fault, _>(Cause::job("account.Repair"), |tx| {
            let (stored, items) = (&stored, &items);
            Box::pin(async move {
                self.take_in(tx, kind, stored, items, None).await?;
                if whole {
                    let to = complete_to.unix_millis();
                    tx.run::<CompleteTo>((kind.code(), stored, to)).await?;
                }
                if older.is_some_and(|end| whole && complete_to >= end) {
                    tx.run::<OlderReady>((row,)).await?;
                }
                Ok(())
            })
        })
        .await?;
        Ok(if whole { complete_to } else { before })
    }

    /// The older periods waited for, moved to the end of the queue before anything is asked: a
    /// run that is cut off leaves none of them at its head.
    async fn take_waiting(&self, ctx: &mut Context) -> Result<Vec<Row>, Fault> {
        let rows = ctx
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move { Ok(rx.all::<WaitingOlder>(()).await?) })
            })
            .await?;
        let links = Row::all(rows)?;
        let ids: Vec<RowId> = links
            .iter()
            .map(|link| link.id("row"))
            .collect::<Result<_, _>>()?;
        ctx.transaction_boxed::<_, Fault, _>(Cause::job("account.PrepareOlder"), |tx| {
            let ids = &ids;
            Box::pin(async move {
                tx.run::<OlderTried>((ids,)).await?;
                Ok(())
            })
        })
        .await?;
        Ok(links)
    }

    /// Fetches the older history that was asked for: all sources at once, for at most
    /// `account.olderWait` and the time of the context, which should last longer. What has not
    /// come by then, or cannot be taken, stays waiting.
    ///
    /// # Errors
    /// Those of the database; the others are still written.
    pub async fn prepare_older(&self, ctx: &mut Context) -> Result<(), Refusal<AccountError>> {
        let links = self.take_waiting(ctx).await?;
        let settings = self.sources.settings().bounded();
        let online = i64::from(settings.history_online).saturating_mul(31 * DAY);
        let end = self.clock.now().unix_millis().saturating_sub(online);
        let end = Instant::from_unix_millis(end).map_err(|_| Fault::Damaged("time"))?;
        // A link that cannot be read is left waiting.
        let waiting: Vec<_> = links
            .into_iter()
            .filter_map(|link| Some((link.kind().ok()?, self.reference(&link).ok()?, link)))
            .collect();
        let mut over = Box::pin(tokio::time::sleep(settings.older_wait));
        let mut running: Running<'_, History> = waiting
            .iter()
            .enumerate()
            .map(|(at, (kind, reference, _))| {
                let target = Target {
                    kind: *kind,
                    reference,
                };
                (at, self.sources.history(target, None))
            })
            .collect();
        let mut failed = None;
        loop {
            let next = ctx.deadline().limit(next_answer(&mut running, &mut over));
            let Ok(Some((at, answer))) = next.await else {
                break;
            };
            let (Ok(history), Some((.., link))) = (answer, waiting.get(at)) else {
                continue;
            };
            if let Err(fault) = self.write_history(ctx, link, history, Some(end)).await {
                failed = failed.or(Some(fault));
            }
        }
        failed.map_or(Ok(()), |fault| Err(fault.into()))
    }

    /// Takes over history of an earlier system: read only, without a movement.
    pub(crate) async fn import(
        &self,
        tx: &mut Tx<'_>,
        request: &ImportEntriesRequest,
    ) -> Result<ImportEntriesResponse, Fault> {
        let account = request.account_id.to_string();
        let link = crate::view::link_in(tx, &account, None).await?;
        let currency = link.currency()?;
        let items = request.entries.iter().map(|e| imported(e, currency));
        let items = items.collect::<Result<Vec<_>, _>>()?;
        let system = request.source_system.to_string();
        let stored = link.text("ref")?;
        let new = self
            .take_in(tx, link.kind()?, stored, &items, Some(&system))
            .await?;
        let stored = u32::try_from(new.len()).map_err(|_| Fault::invalid("entries"))?;
        let sent = u32::try_from(items.len()).map_err(|_| Fault::invalid("entries"))?;
        Ok(ImportEntriesResponse {
            stored,
            repeated_entries: sent.saturating_sub(stored),
        })
    }
}

fn imported(entry: &AccountImportedEntry, currency: Currency) -> Result<Item, Fault> {
    let item = Item {
        source_ref: entry.source_ref.as_str().to_owned(),
        movement_id: None,
        network_ref: None,
        direction: entry.direction,
        amount: entry.amount,
        fee: entry.fee,
        tax: entry.tax,
        state: entry.state,
        r#type: entry.r#type.clone(),
        counterparty_ref: entry.counterparty_ref.clone(),
        payee_name: None,
        merchant_category: None,
        biller_kind: None,
        label_key: None,
        booked_at: Some(entry.booked_at),
        created_at: entry.booked_at,
    };
    if item.amount.currency() != currency || !sound(&item) {
        return Err(Fault::invalid("entries"));
    }
    Ok(item)
}
