// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The calculation: entries are read from the cursor, classified and written step by step.
//! Consent is asked before each step; an entry that comes twice, late or out of order is
//! counted once (`INS-001`, `INS-017`).

use std::collections::BTreeMap;

use aws_lc_rs::hmac;
use kit_contract::{Code, UuidText};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::budget_data::refresh;
use crate::gate::{Standing, hold};
use crate::queries::{Advance, RulesDigest, UpsertEntries};
use crate::recurring_data::observe;
use crate::rules::hex;
use crate::{
    Counterparty, Entry, EntryKind, EntryPage, Fault, InsightCategoryAssigned, InsightEvent,
    InsightModule, InsightState,
};

/// How far a calculation came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Synced {
    /// The history is processed up to now.
    Complete,
    /// More entries wait.
    More,
    /// No consent, a deletion is due or a part did not answer: nothing was read further.
    Stopped,
}

/// The columns of one page, for one statement.
#[derive(Clone, Default)]
struct Page {
    ids: Vec<String>,
    states: Vec<i16>,
    directions: Vec<&'static str>,
    currencies: Vec<&'static str>,
    amounts: Vec<i64>,
    days: Vec<String>,
    receivers: Vec<Option<String>>,
    categories: Vec<String>,
    sources: Vec<&'static str>,
    kinds: Vec<&'static str>,
    originals: Vec<Option<String>>,
    accounts: Vec<String>,
}

impl InsightModule {
    pub(crate) fn receiver(&self, party: &str, other: Option<&Counterparty>) -> Option<String> {
        match other? {
            Counterparty::Party(party) => Some(party.to_string()),
            Counterparty::Outside(key) => {
                // The person is part of the hash, so no key joins two persons.
                let mut context = hmac::Context::with_key(&self.key);
                for part in ["insight.receiver", party, key] {
                    context.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
                    context.update(part.as_bytes());
                }
                Some(format!("h.{}", hex(context.sign().as_ref())))
            }
        }
    }

    /// One entry for each ID, in the latest state that the page holds of it.
    fn columns(&self, party: &str, entries: &[Entry]) -> Result<Page, Fault> {
        let mut latest: BTreeMap<&str, &Entry> = BTreeMap::new();
        for entry in entries {
            let kept = latest.entry(&entry.id).or_insert(entry);
            if entry.state > kept.state {
                *kept = entry;
            }
        }
        let mut page = Page::default();
        for (id, entry) in latest {
            let amount = entry.amount.minor_units();
            if amount < 0 {
                return Err(Fault::Damaged("amount"));
            }
            let (category, source) = self.settings.rules.classify(entry);
            let (kind, original) = match &entry.kind {
                EntryKind::Plain => ("plain", None),
                EntryKind::CashWithdrawal => ("cash", None),
                EntryKind::OwnTransfer => ("own", None),
                EntryKind::Undo { original } => ("undo", Some(original.clone())),
            };
            page.ids.push(id.to_owned());
            page.states.push(entry.state.rank());
            page.directions.push(entry.direction.code());
            page.currencies.push(entry.amount.currency().code());
            page.amounts.push(amount);
            page.days.push(entry.booked_on.to_string());
            page.receivers
                .push(self.receiver(party, entry.counterparty.as_ref()));
            page.categories.push(category.to_owned());
            page.sources.push(source);
            page.kinds.push(kind);
            page.originals.push(original);
            page.accounts.push(entry.account.clone());
        }
        Ok(page)
    }

    /// Reads and classifies at most `steps` pages of the history of a person.
    ///
    /// # Errors
    /// The database did not do the work, or the rules were not admitted (`NotReady`).
    pub async fn sync(
        &self,
        ctx: &mut Context,
        party: PartyId,
        steps: u32,
    ) -> Result<Synced, Fault> {
        let mut new = false;
        let mut done = Synced::More;
        for _ in 0..steps {
            done = self.step(ctx, party, &mut new).await?;
            if done != Synced::More {
                break;
            }
        }
        // A forecast follows new entries; where it cannot be made now, the daily job does.
        if new && done == Synced::Complete {
            let _ = self.renew(ctx, party).await;
        }
        Ok(done)
    }

    async fn step(
        &self,
        ctx: &mut Context,
        party: PartyId,
        new: &mut bool,
    ) -> Result<Synced, Fault> {
        let id = party.to_string();
        let found = self.analysis(ctx, &id).await?;
        let record = match self.standing("insight.Sync", party).await {
            Standing::Allowed(record) if found.state != InsightState::Erasing => record,
            Standing::Ended => {
                self.consent_ended(ctx, party, None).await?;
                return Ok(Synced::Stopped);
            }
            _ => return Ok(Synced::Stopped),
        };
        let number = if found.state == InsightState::Off {
            match self.begin(ctx, party, record).await? {
                Some(number) => number,
                None => return Ok(Synced::Stopped),
            }
        } else if found.record.as_deref() == Some(record.to_string().as_str()) {
            found.consent_no
        } else {
            self.consent_ended(ctx, party, None).await?;
            return Ok(Synced::Stopped);
        };
        let version = self.admitted_version(ctx).await?;
        self.boundaries
            .step_boundary(Boundary::new("insight.Sync", "read", Moment::BeforeChange));
        let cursor = found.cursor.as_deref();
        let page = self.others.entries(party, cursor, self.settings.page_size);
        let Ok(page) = self.in_time(page).await else {
            return Ok(Synced::Stopped);
        };
        // The consent may have ended while the history was read.
        if self.standing("insight.Sync", party).await != Standing::Allowed(record) {
            return Ok(Synced::Stopped);
        }
        *new |= !page.entries.is_empty();
        self.apply(ctx, party, (number, version), found.cursor.clone(), page)
            .await
    }

    async fn admitted_version(&self, ctx: &mut Context) -> Result<i32, Fault> {
        let version =
            i32::try_from(self.settings.rules.version).map_err(|_| Fault::invalid("version"))?;
        let stored = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { Ok::<_, Fault>(rx.optional::<RulesDigest>((version,)).await?) },
                )
            })
            .await?;
        match stored {
            Some((digest,)) if digest == self.rules_digest() => Ok(version),
            _ => Err(crate::InsightError::NotReady.into()),
        }
    }

    /// Writes one page in one transaction: the entries, what they publish and the cursor.
    async fn apply(
        &self,
        ctx: &mut Context,
        party: PartyId,
        (number, version): (i64, i32),
        from: Option<String>,
        page: EntryPage,
    ) -> Result<Synced, Fault> {
        let columns = self.columns(&party.to_string(), &page.entries)?;
        let to = page.cursor.or_else(|| from.clone());
        let more = page.more;
        let today = self.today()?;
        let rules = self.settings.clone();
        self.boundaries
            .step_boundary(Boundary::new("insight.Sync", "write", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("insight.Sync"), |tx| {
            let (columns, from, to) = (columns.clone(), from.clone(), to.clone());
            let rules = rules.clone();
            Box::pin(async move {
                let id = party.to_string();
                hold(tx, &id, number).await?;
                add(tx, party, number, version, &columns).await?;
                // The state first: budgets are computed once the history is whole.
                let moved = (&*id, number, from.as_deref(), to.as_deref(), !more);
                tx.optional::<Advance>(moved).await?;
                let mut receivers: Vec<String> =
                    columns.receivers.iter().flatten().cloned().collect();
                receivers.sort();
                receivers.dedup();
                observe(tx, (party, number), &receivers, today, &rules).await?;
                refresh(tx, party, number, today, rules.sum_rows).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.boundaries
            .step_boundary(Boundary::new("insight.Sync", "write", Moment::AfterChange));
        Ok(if more { Synced::More } else { Synced::Complete })
    }
}

/// Stores the entries that are new or in a later state, and publishes the category of each new
/// one (`INS-016`).
async fn add(
    tx: &mut Tx<'_>,
    party: PartyId,
    number: i64,
    version: i32,
    page: &Page,
) -> Result<(), Fault> {
    let id = party.to_string();
    let params = (
        &*id,
        number,
        version,
        &page.ids[..],
        &page.states[..],
        &page.directions[..],
        &page.currencies[..],
        &page.amounts[..],
        &page.days[..],
        &page.receivers[..],
        &page.categories[..],
        &page.sources[..],
        &page.kinds[..],
        &page.originals[..],
        &page.accounts[..],
    );
    let added = tx.all::<UpsertEntries>(params).await?;
    assigned(tx, party, added).await
}

/// `insight.categoryAssigned` for each entry and its category, with the same commit.
pub(crate) async fn assigned(
    tx: &mut Tx<'_>,
    party: PartyId,
    entries: Vec<(String, String)>,
) -> Result<(), Fault> {
    let id = party.to_string();
    for (entry, category) in entries {
        let event = InsightEvent::CategoryAssigned(InsightCategoryAssigned {
            party_id: party,
            entry_id: UuidText::parse(&entry).map_err(|_| Fault::Damaged("entry"))?,
            category: Code::parse(&category).map_err(|_| Fault::Damaged("category"))?,
        });
        kit_events::write(tx, &id, &event).await?;
    }
    Ok(())
}
