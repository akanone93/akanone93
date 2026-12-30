// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The view: every link with its reading, totals, holds and own choices.

use std::sync::Arc;

use kit_class::{Personal, Purpose};
use kit_contract::{Admitted, Caller, Code, Declared, Token};
use kit_db::{Cause, Context, Tx};
use kit_events::write;
use kit_ids::{Clock, Instant, PartyId, Random};
use kit_money::Currency;
use serde_json::{Value, json};

use crate::fault::Fault;
use crate::queries::{KeepReading, LinksOfId, LinksOfParty, TellStale};
use crate::sources::{Reading, Sources, Target, together, within};
use crate::store::Row;
use crate::totals::{oldest, totals};
use crate::{
    Account, AccountBalanceStale, AccountError, AccountEvent, AccountHold, AccountKind,
    AccountReading, AccountRight, AccountStatus, Approvals, Keys, ListRequest, ListResponse,
    Papers,
};

/// The module over its database.
pub struct AccountModule {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) random: Arc<dyn Random>,
    pub(crate) sources: Arc<dyn Sources>,
    pub(crate) keys: Keys,
    pub(crate) approvals: Option<Arc<dyn Approvals>>,
    pub(crate) papers: Option<Arc<dyn Papers>>,
}

impl core::fmt::Debug for AccountModule {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("AccountModule")
    }
}

/// A text of a person leaves its wrapper to be sealed, hashed or sent back.
pub(crate) struct Use;

impl Purpose for Use {
    fn name(&self) -> &'static str {
        "account_view"
    }
}

/// Whose links the caller sees: its own, those of the company it acts for, or (staff and
/// modules) the one that the object names.
pub(crate) fn whose<O: Declared>(admitted: &Admitted<O>) -> Result<Option<String>, Fault> {
    let principal = admitted.principal();
    match principal.caller() {
        Caller::Staff | Caller::System => Ok(None),
        Caller::Merchant | Caller::Business => principal
            .acting_for()
            .and_then(|other| PartyId::parse(&other.whom().to_string()).ok())
            .map(|party| Some(party.to_string()))
            .ok_or_else(Fault::not_found),
        _ => principal
            .party()
            .map(|party| Some(party.to_string()))
            .ok_or_else(Fault::not_found),
    }
}

/// The live link of an account for this caller; another's account does not exist.
pub(crate) fn live(rows: Vec<(String,)>) -> Result<Row, Fault> {
    let first = Row::all(rows)?.into_iter().next();
    match first {
        Some(link) if link.text("status")? != "removed" => Ok(link),
        _ => Err(Fault::not_found()),
    }
}

/// The same inside a transaction.
pub(crate) async fn link_in(
    tx: &mut Tx<'_>,
    account: &str,
    party: Option<&str>,
) -> Result<Row, Fault> {
    live(tx.all::<LinksOfId>((account, party)).await?)
}

pub(crate) async fn link_of(
    ctx: &mut Context,
    account: &str,
    party: Option<&str>,
) -> Result<Row, Fault> {
    let (account, party) = (account.to_owned(), party.map(str::to_owned));
    let rows = ctx
        .read_boxed::<_, Fault, _>(|rx| {
            let (account, party) = (account.clone(), party.clone());
            Box::pin(async move { Ok(rx.all::<LinksOfId>((&*account, party.as_deref())).await?) })
        })
        .await?;
    live(rows)
}

/// Refuses a viewer, who only reads.
pub(crate) fn not_viewer(link: &Row) -> Result<(), Fault> {
    if link.text("held_as")? == "viewer" {
        return Err(AccountError::RightTooLow.into());
    }
    Ok(())
}

pub(crate) fn code(word: &str) -> Result<Code, Fault> {
    Code::parse(word).map_err(|_| Fault::Damaged("code"))
}

pub(crate) fn mask(number: &str) -> String {
    let keep = number.chars().count().saturating_sub(4);
    let last: String = number.chars().skip(keep).collect();
    format!("•••• {last}")
}

/// A balance or hold in another currency is none of this account, and a hold is never below
/// zero.
fn fits(reading: &Reading, currency: Currency) -> bool {
    reading.available.currency() == currency
        && reading.booked.currency() == currency
        && (reading.holds.iter())
            .all(|hold| hold.amount.currency() == currency && hold.amount.minor_units() >= 0)
}

/// What is known of one link now.
struct Seen {
    link: Row,
    fresh: Option<Reading>,
    failed: bool,
}

impl Seen {
    fn reading(&self, now: Instant, stale_after: i64) -> Result<Option<AccountReading>, Fault> {
        let (available, booked, as_of) = match &self.fresh {
            Some(fresh) => (Some(fresh.available), Some(fresh.booked), Some(fresh.as_of)),
            None => (
                self.link.money("available")?,
                self.link.money("booked")?,
                self.link.instant("read_at"),
            ),
        };
        Ok(as_of.map(|at| AccountReading {
            available,
            booked,
            as_of: Some(at),
            stale: self.failed || age(now, at) > stale_after,
        }))
    }
}

pub(crate) fn age(now: Instant, at: Instant) -> i64 {
    now.unix_millis().saturating_sub(at.unix_millis())
}

pub(crate) fn span(time: core::time::Duration) -> i64 {
    i64::try_from(time.as_millis()).unwrap_or(i64::MAX)
}

pub(crate) fn balance_kind(kind: AccountKind) -> bool {
    matches!(kind, AccountKind::Wallet | AccountKind::BankAccount)
}

impl AccountModule {
    /// A module with its clock, random source, sources and keys.
    #[must_use]
    pub fn new(
        clock: Arc<dyn Clock>,
        random: Arc<dyn Random>,
        sources: Arc<dyn Sources>,
        keys: Keys,
    ) -> Self {
        Self {
            clock,
            random,
            sources,
            keys,
            approvals: None,
            papers: None,
        }
    }

    /// Wires what statements, letters, sharing and top-ups need. Without it they stay refused.
    #[must_use]
    pub fn with_papers(mut self, papers: Arc<dyn Papers>) -> Self {
        self.papers = Some(papers);
        self
    }

    /// The reference by which the source knows the thing of a link.
    pub(crate) fn reference(&self, link: &Row) -> Result<String, Fault> {
        let place = format!("ref:{}", link.text("id")?);
        match link.opened(self, "sealed", &place)? {
            Some(reference) => Ok(reference),
            None => Ok(link.text("ref")?.to_owned()),
        }
    }

    /// Reads the sources of all links at once. Where `cached` is allowed, a young reading is
    /// not read again.
    async fn read_sources(&self, links: Vec<Row>, cached: bool) -> Result<Vec<Seen>, Fault> {
        let settings = self.sources.settings().bounded();
        let now = self.clock.now();
        let mut wanted = Vec::new();
        for link in &links {
            let young = link
                .instant("read_at")
                .is_some_and(|at| age(now, at) <= span(settings.balance_cache));
            let ask = balance_kind(link.kind()?) && !(cached && young);
            wanted.push(if ask {
                Some((link.kind()?, self.reference(link)?, link.currency()?))
            } else {
                None
            });
        }
        let calls = wanted.iter().map(|want| {
            Box::pin(async move {
                let (kind, reference, currency) = want.as_ref()?;
                let target = Target {
                    kind: *kind,
                    reference,
                };
                let read = within(settings.source_wait, self.sources.balance(target)).await;
                Some(read.ok().filter(|r| fits(r, *currency)))
            })
        });
        let answers = together(calls.collect()).await;
        Ok(links
            .into_iter()
            .zip(answers)
            .map(|(link, answer)| {
                let failed = matches!(answer, Some(None));
                let mut fresh = answer.flatten();
                if let Some(reading) = &mut fresh {
                    // A source cannot say that its value comes from the future.
                    reading.as_of = reading.as_of.min(now);
                }
                Seen {
                    link,
                    fresh,
                    failed,
                }
            })
            .collect())
    }

    /// Stores new readings and tells once of a source that has failed too long.
    async fn remember(&self, ctx: &mut Context, seen: &[Seen]) -> Result<(), Fault> {
        let stale_after = span(self.sources.settings().bounded().stale_after);
        let now = self.clock.now();
        let mut readings = Vec::new();
        let mut stale = Vec::new();
        for one in seen {
            if let Some(fresh) = &one.fresh {
                readings.push(json!({"row_id": one.link.text("row")?,
                    "available": fresh.available.minor_units(),
                    "booked": fresh.booked.minor_units(),
                    "read_at": fresh.as_of.unix_millis()}));
            }
            let old = one.link.instant("read_at");
            let long = old.is_some_and(|at| age(now, at) > stale_after);
            if one.failed && long && !one.link.yes("stale_told") {
                let told = (
                    one.link.id("row")?,
                    one.link.entity("id")?,
                    one.link.kind()?,
                );
                stale.push(told);
            }
        }
        if readings.is_empty() && stale.is_empty() {
            return Ok(());
        }
        let readings = Value::Array(readings).to_string();
        let source_code = code("source_down")?;
        ctx.transaction_boxed::<_, Fault, _>(Cause::operation("account.List"), |tx| {
            let (readings, stale, source_code) =
                (readings.clone(), stale.clone(), source_code.clone());
            Box::pin(async move {
                tx.run::<KeepReading>((&readings,)).await?;
                for (row, id, kind) in stale {
                    if tx.run::<TellStale>((row,)).await? > 0 {
                        let event = AccountBalanceStale {
                            link_kind: kind,
                            source_code: source_code.clone(),
                        };
                        write(tx, id, &AccountEvent::BalanceStale(event)).await?;
                    }
                }
                Ok(())
            })
        })
        .await
    }

    /// The account as the answer shows it.
    pub(crate) fn account(
        &self,
        link: &Row,
        reading: Option<AccountReading>,
    ) -> Result<Account, Fault> {
        let settings = self.sources.settings().bounded();
        let kind = link.kind()?;
        let limited = link.text("status")? == "limited";
        let too_old = reading
            .as_ref()
            .and_then(|r| r.as_of)
            .is_some_and(|at| age(self.clock.now(), at) > span(settings.stale_after));
        let reason = if !balance_kind(kind) {
            None
        } else if limited {
            Some("WLT-1753")
        } else if link.text("held_as")? == "viewer" {
            Some("WLT-1754")
        } else if reading.is_none() {
            Some("WLT-1750")
        } else if too_old {
            Some("WLT-1751")
        } else {
            None
        };
        let id = link.text("id")?;
        let number = link.opened(self, "number", &format!("number:{id}"))?;
        let nickname = link.opened(self, "nickname", &format!("nickname:{}", link.text("row")?))?;
        Ok(Account {
            id: link.entity("id")?,
            kind,
            right: match link.text("held_as")? {
                "owner" => AccountRight::Owner,
                "joint_holder" => AccountRight::JointHolder,
                "guardian" => AccountRight::Guardian,
                _ => AccountRight::Viewer,
            },
            currency: link.currency()?,
            status: match link.text("status")? {
                "active" => AccountStatus::Active,
                "limited" => AccountStatus::Limited,
                _ => AccountStatus::Removed,
            },
            nickname: nickname.map(Personal::new),
            masked_number: number.map(|n| Personal::new(mask(&n))),
            reason_class: link.code("reason"),
            next_step: link.code("step"),
            hidden: link.yes("hidden"),
            on_start: link.yes("on_start"),
            position: link
                .number("position")
                .and_then(|p| u32::try_from(p).ok())
                .unwrap_or(0),
            reading,
            payable: balance_kind(kind) && reason.is_none(),
            not_payable_reason: reason.map(code).transpose()?,
        })
    }

    pub(crate) async fn view(
        &self,
        ctx: &mut Context,
        party: Option<String>,
        request: ListRequest,
    ) -> Result<ListResponse, Fault> {
        // The request names no customer: for staff and modules there is no list.
        let party = party.ok_or_else(Fault::not_found)?;
        let size = page_size(request.page_size)?;
        let scope = format!("list|{party}|{}", request.include_hidden);
        let from = match &request.page_token {
            Some(token) => self
                .keys
                .read_mark(&scope, token.as_str())?
                .parse::<usize>()
                .map_err(|_| Fault::invalid("page_token"))?,
            None => 0,
        };
        let asked = party.clone();
        let rows = ctx
            .read_boxed::<_, Fault, _>(|rx| {
                let party = asked.clone();
                Box::pin(async move { Ok(rx.all::<LinksOfParty>((&party,)).await?) })
            })
            .await?;
        let seen = self.read_sources(Row::all(rows)?, true).await?;
        self.remember(ctx, &seen).await?;
        let stale_after = span(self.sources.settings().bounded().stale_after);
        let now = self.clock.now();
        let mut accounts = Vec::new();
        for one in &seen {
            let reading = one.reading(now, stale_after)?;
            accounts.push(self.account(&one.link, reading)?);
        }
        // The answer is as old as the oldest amount that a total holds.
        let as_of = oldest(&accounts, now);
        let totals = totals(&accounts)?;
        let estimate = self.estimate(&totals).await;
        accounts.retain(|a| request.include_hidden || !a.hidden);
        accounts.sort_by_key(|a| (a.kind.code(), a.position));
        let more = from.saturating_add(size) < accounts.len();
        let next = more.then(|| {
            self.keys
                .mark(&scope, &from.saturating_add(size).to_string())
        });
        Ok(ListResponse {
            accounts: accounts.into_iter().skip(from).take(size).collect(),
            totals: totals.into_iter().flatten().collect(),
            estimate,
            next_page_token: next.as_deref().map(token).transpose()?,
            as_of,
        })
    }

    pub(crate) async fn one(
        &self,
        ctx: &mut Context,
        account: &str,
        party: Option<&str>,
    ) -> Result<(Account, Vec<AccountHold>), Fault> {
        let link = link_of(ctx, account, party).await?;
        let seen = self.read_sources(vec![link], false).await?;
        self.remember(ctx, &seen).await?;
        let one = seen.first().ok_or_else(Fault::not_found)?;
        let stale_after = span(self.sources.settings().bounded().stale_after);
        let reading = one.reading(self.clock.now(), stale_after)?;
        let holds = one.fresh.iter().flat_map(|r| &r.holds).take(1000);
        let holds = holds.map(|h| AccountHold {
            amount: h.amount,
            reason_code: h.reason.clone(),
            ends_at: h.ends_at,
        });
        let holds = holds.collect();
        let mut account = self.account(&one.link, reading)?;
        // The name that the customer chose is for the customer.
        if party.is_none() {
            account.nickname = None;
        }
        Ok((account, holds))
    }
}

pub(crate) fn page_size(asked: Option<u32>) -> Result<usize, Fault> {
    match asked.unwrap_or(20) {
        size @ 1..=100 => usize::try_from(size).map_err(|_| Fault::invalid("page_size")),
        _ => Err(Fault::invalid("page_size")),
    }
}

pub(crate) fn token(mark: &str) -> Result<Token, Fault> {
    Token::parse(mark).map_err(|_| Fault::Damaged("token"))
}
