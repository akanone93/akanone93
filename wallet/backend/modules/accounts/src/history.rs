// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The history index: taking items in, listing, one entry, search, notes and repair.

use std::collections::BTreeSet;

use kit_class::Personal;
use kit_contract::{Code, EntityRef, Refusal, UuidText};
use kit_db::{Cause, Context, RowId, Tx};
use kit_events::write;
use kit_ids::{BankAccountId, BusinessDate, Instant, MovementId};
use kit_money::{Currency, Money};
use serde_json::{Map, Value, json};

use crate::fault::Fault;
use crate::queries::{
    AddNoteTerms, AskOlder, Categorise, CompleteTo, DropNoteTerms, EntryById, LinksOfId,
    ListEntries, OlderOf, OlderReady, PartiesOfRef, SearchEntries, SeeEntries, SetNote,
    WaitingOlder,
};
use crate::seal::hex;
use crate::sources::{History, Item, Target, within};
use crate::store::{Row, row_id, uuid_text};
use crate::view::{Use, code, link_of, not_viewer, page_size, span, token};
use crate::{
    AccountDirection, AccountEntry, AccountEntryAdded, AccountEntryState, AccountError,
    AccountEvent, AccountImportedEntry, AccountKind, AccountModule, AccountTimelineStep,
    GetEntryResponse, ImportEntriesRequest, ImportEntriesResponse, ListEntriesRequest,
    ListEntriesResponse, SearchRequest, SearchResponse,
};

const DAY: i64 = 86_400_000;

/// The words of a text, lower case, of at least two characters.
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 2)
        .map(str::to_lowercase)
        .take(50)
}

fn state_of(word: &str) -> Result<AccountEntryState, Fault> {
    Ok(match word {
        "pending" => AccountEntryState::Pending,
        "completed" => AccountEntryState::Completed,
        "failed" => AccountEntryState::Failed,
        "returned" => AccountEntryState::Returned,
        "reversed" => AccountEntryState::Reversed,
        "refunded" => AccountEntryState::Refunded,
        _ => return Err(Fault::Damaged("state")),
    })
}

fn direction_of(word: &str) -> Result<AccountDirection, Fault> {
    match word {
        "in" => Ok(AccountDirection::In),
        "out" => Ok(AccountDirection::Out),
        _ => Err(Fault::Damaged("direction")),
    }
}

fn movement_of(row: &Row) -> Result<Option<MovementId>, Fault> {
    let id = row.opt("movement_id").map(MovementId::parse);
    id.transpose().map_err(|_| Fault::Damaged("movement_id"))
}

fn uuid_of(text: &str) -> Result<UuidText, Fault> {
    UuidText::parse(text).map_err(|_| Fault::Damaged("id"))
}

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

    fn terms(&self, party: &str, text: &str, whole: bool) -> Vec<String> {
        let mut terms = BTreeSet::new();
        for word in words(text) {
            let longest = word.chars().count().min(10);
            let shortest = if whole { longest } else { 2 };
            for length in shortest..=longest {
                let prefix: String = word.chars().take(length).collect();
                let hash = self
                    .keys
                    .hash("word", &[party.as_bytes(), prefix.as_bytes()]);
                terms.insert(hex(&hash));
            }
        }
        terms.into_iter().collect()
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
        let kind = link.kind()?;
        let reference = self.reference(link)?;
        let target = Target {
            kind,
            reference: &reference,
        };
        let wait = self.sources.settings().source_wait;
        let history = within(wait, self.sources.history(target, since)).await;
        let History { items, complete_to } = history.map_err(|_| Fault::down())?;
        let complete_to = complete_to.min(self.clock.now());
        let stored = link.text("ref")?.to_owned();
        ctx.transaction_boxed::<_, Fault, _>(Cause::job("account.Repair"), |tx| {
            let (stored, items) = (&stored, &items);
            Box::pin(async move {
                self.take_in(tx, kind, stored, items, None).await?;
                let to = complete_to.unix_millis();
                tx.run::<CompleteTo>((kind.code(), stored, to)).await?;
                Ok(())
            })
        })
        .await?;
        Ok(complete_to)
    }

    /// Fetches the older history that was asked for. A source that is down leaves it waiting.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn prepare_older(&self, ctx: &mut Context) -> Result<(), Refusal<AccountError>> {
        let rows = ctx
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move { Ok(rx.all::<WaitingOlder>(()).await?) })
            })
            .await?;
        for link in Row::all(rows)? {
            if self.repair(ctx, &link, None).await.is_err() {
                continue;
            }
            let row = link.id("row")?;
            ctx.transaction_boxed::<_, Fault, _>(Cause::job("account.PrepareOlder"), |tx| {
                Box::pin(async move {
                    tx.run::<OlderReady>((row,)).await?;
                    Ok(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// One entry as the answer shows it; names and notes only for its own party.
    fn entry(&self, row: &Row, own: Option<&str>) -> Result<AccountEntry, Fault> {
        let name = match (own, row.opt("payee_from")) {
            (Some(_), Some(from)) => row.opened(self, "payee", &format!("payee:{from}"))?,
            _ => None,
        };
        Ok(AccountEntry {
            id: uuid_of(row.text("id")?)?,
            account_id: row.entity("account")?,
            movement_id: movement_of(row)?,
            direction: direction_of(row.text("direction")?)?,
            amount: row.money("amount")?.ok_or(Fault::Damaged("amount"))?,
            fee: row.money("fee")?,
            tax: row.money("tax")?,
            state: state_of(row.text("state")?)?,
            r#type: code(row.text("type")?)?,
            category: code(row.text("category")?)?,
            counterparty_ref: row
                .opt("counterparty_ref")
                .map(EntityRef::parse)
                .transpose()
                .map_err(|_| Fault::Damaged("counterparty"))?,
            counterparty_name: name.map(Personal::new),
            taken_over: row.yes("taken_over"),
            taken_over_from: row.code("source_system"),
            booked_at: row.instant("booked_at"),
            created_at: row
                .instant("created_at")
                .ok_or(Fault::Damaged("created_at"))?,
        })
    }

    /// Refuses a period older than the index shows directly until it has been fetched.
    async fn older(&self, ctx: &mut Context, row: RowId) -> Result<(), Fault> {
        let ready = ctx
            .transaction_boxed::<_, Fault, _>(Cause::operation("account.ListEntries"), |tx| {
                Box::pin(async move {
                    tx.run::<AskOlder>((row,)).await?;
                    Ok(tx.optional::<OlderOf>((row,)).await?)
                })
            })
            .await?;
        if ready != Some((true,)) {
            return Err(AccountError::HistoryPreparing.into());
        }
        Ok(())
    }

    pub(crate) async fn history(
        &self,
        ctx: &mut Context,
        party: Option<String>,
        request: ListEntriesRequest,
    ) -> Result<ListEntriesResponse, Fault> {
        let account = request.account_id.to_string();
        let link = link_of(ctx, &account, party.as_deref()).await?;
        let size = page_size(request.page_size)?;
        let settings = self.sources.settings().bounded();
        let now = self.clock.now();
        let online = i64::from(settings.history_online).saturating_mul(31 * DAY);
        let cutoff = now.unix_millis().saturating_sub(online);
        let day = |date: Option<BusinessDate>| {
            date.map(|d| Instant::parse(&format!("{d}T00:00:00.000Z")))
                .transpose()
                .map_err(|_| Fault::invalid("date"))
                .map(|at| at.map(Instant::unix_millis))
        };
        let from = day(request.from_date)?;
        let to = day(request.to_date)?.map(|at| at.saturating_add(DAY));
        if from.is_some_and(|at| at < cutoff) || to.is_some_and(|at| at <= cutoff) {
            self.older(ctx, link.id("row")?).await?;
        }
        let mut complete = link
            .instant("complete_to")
            .ok_or(Fault::Damaged("complete_to"))?;
        if now.unix_millis().saturating_sub(complete.unix_millis()) > span(settings.index_lag) {
            // Where the source is down, the answer states how far it is complete.
            complete = self
                .repair(ctx, &link, Some(complete))
                .await
                .unwrap_or(complete);
        }
        let currency = link.currency()?;
        let minor = |money: Option<Money>| match money {
            Some(m) if m.currency() != currency => Err(Fault::invalid("amount")),
            other => Ok(other.map(Money::minor_units)),
        };
        let filters = json!({"type": request.r#type.as_ref().map(ToString::to_string),
            "counterparty": request.counterparty_ref.as_ref().map(ToString::to_string),
            "min": minor(request.min_amount)?, "max": minor(request.max_amount)?,
            "from": from.or(Some(cutoff)), "to": to,
            "direction": request.direction.map(AccountDirection::code),
            "state": request.state.map(AccountEntryState::code),
            "category": request.category.as_ref().map(ToString::to_string)});
        // The default lower bound moves with the clock and is no part of the scope of a mark.
        let scope = format!(
            "entries|{}|{account}|{:?}",
            link.text("party")?,
            (
                &filters.get("type"),
                &filters.get("counterparty"),
                &filters.get("min"),
                &filters.get("max"),
                from,
                to,
                &filters.get("direction"),
                &filters.get("state"),
                &filters.get("category")
            )
        );
        let after = request.page_token.as_ref().map(|t| {
            let body = self.keys.read_mark(&scope, t.as_str())?;
            Mark::read(body).ok_or(Fault::invalid("page_token"))
        });
        let after = after.transpose()?;
        let snapshot = after.as_ref().map_or(now.unix_millis(), |m| m.snapshot);
        let filters = filters.to_string();
        let row = link.id("row")?;
        let take = i64::try_from(size.saturating_add(1)).unwrap_or(i64::MAX);
        let rows = ctx
            .read_boxed::<_, Fault, _>(|rx| {
                let (filters, after) = (filters.clone(), after.clone());
                Box::pin(async move {
                    let pending = after.as_ref().is_some_and(|m| m.pending);
                    let time = after.as_ref().map_or(0, |m| m.time);
                    let id = after.map(|m| m.id);
                    let params = (row, &*filters, snapshot, pending, time, id, take);
                    Ok(rx.all::<ListEntries>(params).await?)
                })
            })
            .await?;
        let rows = Row::all(rows)?;
        let next = match rows.get(size.saturating_sub(1)) {
            Some(last) if rows.len() > size => Some(token(self.keys.mark(
                &scope,
                &format!(
                    "{}.{}.{snapshot}.{}",
                    u8::from(last.text("state")? == "pending"),
                    last.number("sort_at").ok_or(Fault::Damaged("sort_at"))?,
                    last.text("id")?
                ),
            ))?),
            _ => None,
        };
        let own = party.as_deref();
        let entries = rows.iter().take(size).map(|r| self.entry(r, own));
        Ok(ListEntriesResponse {
            entries: entries.collect::<Result<_, _>>()?,
            next_page_token: next,
            as_of: complete,
        })
    }

    /// An entry of an account of this party, or of any for staff.
    async fn found(
        &self,
        ctx: &mut Context,
        entry: &UuidText,
        party: Option<String>,
    ) -> Result<Row, Fault> {
        let id = row_id(&entry.to_string()).ok_or_else(Fault::not_found)?;
        let rows = ctx
            .read_boxed::<_, Fault, _>(|rx| {
                let party = party.clone();
                Box::pin(async move { Ok(rx.all::<EntryById>((id, party.as_deref())).await?) })
            })
            .await?;
        Row::all(rows)?
            .into_iter()
            .next()
            .ok_or_else(Fault::not_found)
    }

    pub(crate) async fn one_entry(
        &self,
        ctx: &mut Context,
        party: Option<String>,
        entry: &UuidText,
    ) -> Result<GetEntryResponse, Fault> {
        let row = self.found(ctx, entry, party.clone()).await?;
        let note = match &party {
            Some(party) => {
                row.opened(self, "note", &format!("note:{}:{party}", row.text("id")?))?
            }
            None => None,
        };
        let entry = self.entry(&row, party.as_deref())?;
        let movement = match entry.movement_id {
            Some(id) => {
                let wait = self.sources.settings().source_wait;
                let read = within(wait, self.sources.movement(id)).await;
                read.map_err(|_| Fault::down())?
            }
            None => None,
        };
        let timeline = movement.iter().flat_map(|m| &m.timeline);
        let timeline = timeline.map(|(state, at)| AccountTimelineStep {
            state: state.clone(),
            reached_at: *at,
        });
        Ok(GetEntryResponse {
            timeline: timeline.collect(),
            movement_reference: movement.as_ref().map(|m| m.reference.clone()),
            related_movement_id: movement.as_ref().and_then(|m| m.related),
            note: note.map(Personal::new),
            entry,
        })
    }

    pub(crate) async fn find(
        &self,
        ctx: &mut Context,
        party: Option<String>,
        request: SearchRequest,
    ) -> Result<SearchResponse, Fault> {
        // A search is over the words of one party; the request of staff names none.
        let party = party.ok_or_else(Fault::not_found)?;
        let size = page_size(request.page_size)?;
        let terms = self.terms(&party, request.query.reveal_for(&Use), true);
        if terms.len() > 10 {
            return Err(Fault::invalid("query"));
        }
        let scope = format!("search|{party}|{}", terms.join(","));
        let after = match &request.page_token {
            Some(t) => {
                let body = self.keys.read_mark(&scope, t.as_str())?;
                let mut parts = body.split('.');
                let time = parts.next().and_then(|t| t.parse::<i64>().ok());
                let id = parts.next().and_then(row_id);
                Some(time.zip(id).ok_or(Fault::invalid("page_token"))?)
            }
            None => None,
        };
        let wanted = i64::try_from(terms.len()).unwrap_or(i64::MAX);
        let take = i64::try_from(size.saturating_add(1)).unwrap_or(i64::MAX);
        let list = json!(terms).to_string();
        let asked = party.clone();
        let rows = if terms.is_empty() {
            Vec::new()
        } else {
            ctx.read_boxed::<_, Fault, _>(|rx| {
                let (party, list) = (asked.clone(), list.clone());
                Box::pin(async move {
                    let time = after.map_or(0, |a| a.0);
                    let id = after.map(|a| a.1);
                    let params = (&*party, &*list, wanted, time, id, take);
                    Ok(rx.all::<SearchEntries>(params).await?)
                })
            })
            .await?
        };
        let rows = Row::all(rows)?;
        let next = match rows.get(size.saturating_sub(1)) {
            Some(last) if rows.len() > size => {
                let time = last.number("sort_at").ok_or(Fault::Damaged("sort_at"))?;
                let body = format!("{time}.{}", last.text("id")?);
                Some(token(self.keys.mark(&scope, &body))?)
            }
            _ => None,
        };
        let entries = rows.iter().take(size).map(|r| self.entry(r, Some(&party)));
        Ok(SearchResponse {
            entries: entries.collect::<Result<_, _>>()?,
            next_page_token: next,
            as_of: self.clock.now(),
        })
    }

    /// Writes the note of the party on its entry; a viewer writes none.
    pub(crate) async fn note(
        &self,
        tx: &mut Tx<'_>,
        party: &str,
        entry: &UuidText,
        note: Option<&str>,
    ) -> Result<(), Fault> {
        let id = row_id(&entry.to_string()).ok_or_else(Fault::not_found)?;
        let rows = tx.all::<EntryById>((id, Some(party))).await?;
        let row = Row::all(rows)?.into_iter().next();
        let row = row.ok_or_else(Fault::not_found)?;
        let account = row.text("account")?;
        let links = tx.all::<LinksOfId>((account, Some(party))).await?;
        not_viewer(&crate::view::live(links)?)?;
        let sealed = note
            .map(|text| {
                self.keys
                    .seal(&format!("note:{}:{party}", row.text("id")?), text)
            })
            .transpose()?;
        tx.run::<SetNote>((id, party, sealed.as_deref())).await?;
        tx.run::<DropNoteTerms>((id, party)).await?;
        if let Some(text) = note {
            let terms = json!(self.terms(party, text, false)).to_string();
            tx.run::<AddNoteTerms>((id, party, &terms)).await?;
        }
        Ok(())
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

/// Where a page ended.
#[derive(Clone, Copy)]
struct Mark {
    pending: bool,
    time: i64,
    snapshot: i64,
    id: RowId,
}

impl Mark {
    fn read(body: &str) -> Option<Self> {
        let mut parts = body.split('.');
        Some(Self {
            pending: parts.next()? == "1",
            time: parts.next()?.parse().ok()?,
            snapshot: parts.next()?.parse().ok()?,
            id: row_id(parts.next()?)?,
        })
    }
}
