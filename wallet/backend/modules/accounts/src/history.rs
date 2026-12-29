// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The history index: taking items in, listing, one entry, search, notes and repair.

use std::collections::BTreeSet;

use kit_class::Personal;
use kit_contract::{EntityRef, UuidText};
use kit_db::{Cause, Context, RowId, Tx};
use kit_ids::{BusinessDate, Instant, MovementId};
use kit_money::Money;
use serde_json::json;

use crate::fault::Fault;
use crate::queries::{
    AddNoteTerms, AskOlder, DropNoteTerms, EntryById, LinksOfId, ListEntries, OlderOf,
    SearchEntries, SetNote,
};
use crate::seal::hex;
use crate::sources::within;
use crate::store::{Row, row_id};
use crate::view::{Use, code, link_of, not_viewer, page_size, span, token};
use crate::{
    AccountDirection, AccountEntry, AccountEntryState, AccountError, AccountModule,
    AccountTimelineStep, GetEntryResponse, ListEntriesRequest, ListEntriesResponse, SearchRequest,
    SearchResponse,
};

pub(crate) const DAY: i64 = 86_400_000;

/// The words of a text, lower case, of at least two characters.
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 2)
        .map(str::to_lowercase)
        .take(50)
}

pub(crate) fn state_of(word: &str) -> Result<AccountEntryState, Fault> {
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

pub(crate) fn direction_of(word: &str) -> Result<AccountDirection, Fault> {
    match word {
        "in" => Ok(AccountDirection::In),
        "out" => Ok(AccountDirection::Out),
        _ => Err(Fault::Damaged("direction")),
    }
}

pub(crate) fn movement_of(row: &Row) -> Result<Option<MovementId>, Fault> {
    let id = row.opt("movement_id").map(MovementId::parse);
    id.transpose().map_err(|_| Fault::Damaged("movement_id"))
}

pub(crate) fn uuid_of(text: &str) -> Result<UuidText, Fault> {
    UuidText::parse(text).map_err(|_| Fault::Damaged("id"))
}

impl AccountModule {
    pub(crate) fn terms(&self, party: &str, text: &str, whole: bool) -> Vec<String> {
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
    pub(crate) async fn older(&self, ctx: &mut Context, row: RowId) -> Result<(), Fault> {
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
        let older = from.is_some_and(|at| at < cutoff) || to.is_some_and(|at| at <= cutoff);
        if older {
            self.older(ctx, link.id("row")?).await?;
        }
        // Without a start date the list begins with what is listed directly.
        let lower = from.or((!older).then_some(cutoff));
        let mut complete = link
            .instant("complete_to")
            .ok_or(Fault::Damaged("complete_to"))?;
        if now.unix_millis().saturating_sub(complete.unix_millis()) > span(settings.index_lag) {
            // Where the source is down, the answer states how far it is complete. A link that
            // has never been built asks for everything.
            let since = Some(complete).filter(|at| at.unix_millis() > 0);
            complete = self.repair(ctx, &link, since).await.unwrap_or(complete);
        }
        let currency = link.currency()?;
        let minor = |money: Option<Money>| match money {
            Some(m) if m.currency() != currency => Err(Fault::invalid("amount")),
            other => Ok(other.map(Money::minor_units)),
        };
        let filters = json!({"type": request.r#type.as_ref().map(ToString::to_string),
            "counterparty": request.counterparty_ref.as_ref().map(ToString::to_string),
            "min": minor(request.min_amount)?, "max": minor(request.max_amount)?,
            "from": lower, "to": to,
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
        let version = after.as_ref().map(|m| m.version);
        let filters = filters.to_string();
        let row = link.id("row")?;
        let take = i64::try_from(size.saturating_add(1)).unwrap_or(i64::MAX);
        let rows = ctx
            .read_boxed::<_, Fault, _>(|rx| {
                let filters = filters.clone();
                Box::pin(async move {
                    let pending = after.as_ref().is_some_and(|m| m.pending);
                    let time = after.as_ref().map_or(0, |m| m.time);
                    let id = after.map(|m| m.id);
                    let params = (row, &*filters, snapshot, version, pending, time, id, take);
                    Ok(rx.all::<ListEntries>(params).await?)
                })
            })
            .await?;
        let rows = Row::all(rows)?;
        let next = match rows.get(size.saturating_sub(1)) {
            Some(last) if rows.len() > size => {
                let body = Mark::write(last, snapshot)?;
                Some(token(&self.keys.mark(&scope, &body))?)
            }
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
                let movement = read.map_err(|_| Fault::down())?;
                // The answer for another movement is no answer.
                if movement.as_ref().is_some_and(|m| m.id != id) {
                    return Err(Fault::down());
                }
                movement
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
            movement_reference: movement.as_ref().map(|m| m.reference),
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
                let mut fields = body.split('.');
                let time = fields.next().and_then(|t| t.parse::<i64>().ok());
                let id = fields.next().and_then(row_id);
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
            Some(end) if rows.len() > size => {
                // The time an entry was made never changes, so no page repeats or loses one.
                let time = end.number("created_at");
                let time = time.ok_or(Fault::Damaged("created_at"))?;
                let body = format!("{time}.{}", end.text("id")?);
                Some(token(&self.keys.mark(&scope, &body))?)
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
}

/// Where a page ended, and what the first page saw: the time of it and the last change number.
#[derive(Clone, Copy)]
struct Mark {
    pending: bool,
    time: i64,
    snapshot: i64,
    version: i64,
    id: RowId,
}

impl Mark {
    /// The mark that stands after this row.
    fn write(row: &Row, snapshot: i64) -> Result<String, Fault> {
        let number = |name: &'static str| row.number(name).ok_or(Fault::Damaged(name));
        Ok(format!(
            "{}.{}.{snapshot}.{}.{}",
            u8::from(row.yes("pend")),
            number("sort_at")?,
            number("version")?,
            row.text("id")?
        ))
    }

    fn read(body: &str) -> Option<Self> {
        let mut parts = body.split('.');
        Some(Self {
            pending: parts.next()? == "1",
            time: parts.next()?.parse().ok()?,
            snapshot: parts.next()?.parse().ok()?,
            version: parts.next()?.parse().ok()?,
            id: row_id(parts.next()?)?,
        })
    }
}
