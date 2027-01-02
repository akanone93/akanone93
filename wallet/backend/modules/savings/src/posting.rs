// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stored accrual and posting of the interest of goals (`SAV-021..026`). A day is recorded
//! once, a corrected balance beside it; a posting is claimed once for its account and period,
//! sent under its ID and asked for again after an unknown answer. No interest is accrued or
//! posted for a product of the Islamic type, whose terms give no accrual.

use std::collections::BTreeMap;

use jiff::civil::Date;
use kit_contract::{EntityRef, Refusal};
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_money::{Currency, Money};
use serde::Deserialize;
use serde_json::json;

use crate::common::{date, read_row, rid, row};
use crate::fault::{Fault, refusal};
use crate::ports::{MoveKind, Moved, Outside, Transfer};
use crate::queries::{
    ClaimPosting, FinishPosting, InterestGoals, InterestTotals, NoteDays, NoteRate, Notices,
    OpenPostings,
};
use crate::rules::{fresh_id, uuid_text};
use crate::tell::{SavingsEvent, tell, whose_now};
use crate::{
    ProductTerms, SavingsError, SavingsInterestPosted, SavingsModule, SavingsRateChanged, accrue,
    posting, terms_on,
};

/// The most days that one call catches up for one account.
const DAYS_AT_ONCE: usize = 400;

/// A goal that earns interest.
#[derive(Deserialize)]
struct Earning {
    id: String,
    pot: String,
    product: String,
    currency: String,
    created: String,
}

/// What has accrued and what was posted.
#[derive(Deserialize)]
struct Totals {
    accrued: String,
    decimals: u8,
    posted: i64,
}

#[derive(Deserialize)]
struct Stored {
    totals: String,
    last: Option<String>,
}

#[derive(Deserialize)]
struct Claimed {
    id: String,
    subject_id: String,
    currency: String,
    pot: String,
    gross: i64,
    tax: i64,
    net: i64,
}

#[derive(Deserialize)]
struct Notice {
    product: String,
    version: u32,
    on: String,
}

/// Which day to start at, and whether only that account is meant.
#[derive(Clone, Copy)]
pub(crate) struct Span {
    pub(crate) only: Option<RowId>,
    pub(crate) again_from: Option<Date>,
    pub(crate) through: Date,
}

impl<O: Outside> SavingsModule<O> {
    /// The day job after `ledger.dayClosed`: announces new terms and records every day up to
    /// the closed one that is not yet recorded. An account whose balance is not answered
    /// keeps its gap for the next call.
    ///
    /// # Errors
    /// The general refusal if the database cannot answer.
    pub async fn accrue_interest(
        &self,
        ctx: &mut Context,
        closed: Date,
    ) -> Result<(), Refusal<SavingsError>> {
        let span = Span {
            only: None,
            again_from: None,
            through: closed,
        };
        let work = async {
            self.announce_rates(ctx).await?;
            self.accrue_span(ctx, span).await
        };
        work.await.map_err(refusal)
    }

    /// A balance of a pot was corrected by a later value date (`SAV-025`): the days from
    /// that date are calculated again, and the next posting carries the difference.
    ///
    /// # Errors
    /// The general refusal if the database cannot answer.
    pub async fn recalculate_interest(
        &self,
        ctx: &mut Context,
        goal: kit_ids::SavingsId,
        from: Date,
        closed: Date,
    ) -> Result<(), Refusal<SavingsError>> {
        let span = Span {
            only: Some(rid!(goal)),
            again_from: Some(from),
            through: closed,
        };
        self.accrue_span(ctx, span).await.map_err(refusal)
    }

    /// The posting job: one `interest` movement for each account for the period that ends on
    /// `to`, however often it runs (`SAV-022`).
    ///
    /// # Errors
    /// The general refusal if the database cannot answer. A posting without a clear answer
    /// stays open for the next call.
    pub async fn post_interest(
        &self,
        ctx: &mut Context,
        to: Date,
    ) -> Result<(), Refusal<SavingsError>> {
        let span = Span {
            only: None,
            again_from: None,
            through: to,
        };
        let period = to.strftime("%Y-%m").to_string();
        self.post_span(ctx, span, &period).await.map_err(refusal)
    }

    pub(crate) async fn post_span(
        &self,
        ctx: &mut Context,
        span: Span,
        period: &str,
    ) -> Result<(), Fault> {
        self.send_postings(ctx, span.only).await?;
        self.accrue_span(ctx, span).await?;
        let mut after = None;
        loop {
            let goals = self.earning(ctx, after, span.only).await?;
            for goal in &goals {
                after = row(&goal.id);
                self.claim_posting(ctx, goal, span.through, period).await?;
            }
            if goals.len() < 500 {
                break;
            }
        }
        self.send_postings(ctx, span.only).await
    }

    async fn earning(
        &self,
        ctx: &mut Context,
        after: Option<RowId>,
        only: Option<RowId>,
    ) -> Result<Vec<Earning>, Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { Ok::<_, Fault>(rx.all::<InterestGoals>((after, only)).await?) },
                )
            })
            .await?;
        rows.iter().map(|(text,)| read_row(text)).collect()
    }

    async fn informed(
        &self,
        ctx: &mut Context,
    ) -> Result<BTreeMap<String, Vec<(u32, Date)>>, Fault> {
        let rows = ctx
            .read_boxed(|rx| Box::pin(async move { Ok::<_, Fault>(rx.all::<Notices>(()).await?) }))
            .await?;
        let mut found: BTreeMap<String, Vec<(u32, Date)>> = BTreeMap::new();
        for (text,) in &rows {
            let notice: Notice = read_row(text)?;
            let on = date(&notice.on)?;
            found
                .entry(notice.product)
                .or_default()
                .push((notice.version, on));
        }
        Ok(found)
    }

    /// Tells once of each new version of the terms (`SAV-024`): the notice period of a lower
    /// rate starts here.
    async fn announce_rates(&self, ctx: &mut Context) -> Result<(), Fault> {
        let settings = self.outside.settings();
        let today = self.outside.today().to_string();
        let informed = self.informed(ctx).await?;
        for terms in settings.terms.iter().filter(|t| t.is_valid() && !t.islamic) {
            let told = informed.get(&terms.product);
            if told.is_some_and(|told| told.iter().any(|(v, _)| *v == terms.version)) {
                continue;
            }
            self.announce(ctx, terms, &today).await?;
        }
        Ok(())
    }

    async fn announce(
        &self,
        ctx: &mut Context,
        terms: &ProductTerms,
        today: &str,
    ) -> Result<(), Fault> {
        let top = terms.tiers.iter().map(|t| t.rate_ppm).max().unwrap_or(0);
        let event = SavingsRateChanged {
            product_code: crate::goals::code(&terms.product)?,
            date: kit_ids::BusinessDate::parse(&terms.from.to_string())
                .map_err(|_| Fault::Damaged)?,
            rate: kit_money::Ppm::new(top).map_err(|_| Fault::Damaged)?,
        };
        self.boundaries
            .step_boundary(Boundary::new("Interest", "announce", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.Interest"), |tx| {
            let event = event.clone();
            Box::pin(async move {
                let params = (&*terms.product, i64::from(terms.version), today);
                let new = tx.optional::<NoteRate>(params).await?;
                // The first version of a product is no change.
                if new.is_some_and(|(word,)| word == "NEW") && terms.version > 1 {
                    // A product has no ID: the event is about the day it starts.
                    let subject = terms.from;
                    tell(tx, subject, SavingsEvent::RateChanged(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn totals(
        &self,
        ctx: &mut Context,
        subject: RowId,
        to: Date,
    ) -> Result<(Totals, Option<Date>), Fault> {
        let to = to.to_string();
        let found = ctx
            .read_boxed(|rx| {
                let to = &to;
                Box::pin(async move {
                    Ok::<_, Fault>(
                        rx.optional::<InterestTotals>((subject, to.as_str()))
                            .await?,
                    )
                })
            })
            .await?;
        let stored: Stored = read_row(&found.ok_or(Fault::Damaged)?.0)?;
        let last = stored.last.as_deref().map(date).transpose()?;
        Ok((read_row(&stored.totals)?, last))
    }

    pub(crate) async fn accrue_span(&self, ctx: &mut Context, span: Span) -> Result<(), Fault> {
        let settings = self.outside.settings();
        let informed = self.informed(ctx).await?;
        let mut after = None;
        loop {
            let goals = self.earning(ctx, after, span.only).await?;
            for goal in &goals {
                let id = row(&goal.id).ok_or(Fault::Damaged)?;
                after = Some(id);
                let (_, last) = self.totals(ctx, id, span.through).await?;
                let next = last.and_then(|d| d.tomorrow().ok());
                let first = match span.again_from {
                    Some(again) => again.max(date(&goal.created)?),
                    None => next.map_or_else(|| date(&goal.created), Ok)?,
                };
                let told = informed.get(&goal.product).map_or(&[][..], Vec::as_slice);
                let days = self
                    .days_of(goal, first, span.through, &settings, told)
                    .await?;
                self.store_days(ctx, days).await?;
            }
            if goals.len() < 500 {
                return Ok(());
            }
        }
    }

    /// The days of one goal, as far as their balances are answered.
    async fn days_of(
        &self,
        goal: &Earning,
        first: Date,
        through: Date,
        settings: &crate::Settings,
        told: &[(u32, Date)],
    ) -> Result<Vec<serde_json::Value>, Fault> {
        let pot = kit_ids::WalletId::from_bytes(*row(&goal.pot).ok_or(Fault::Damaged)?.as_bytes())
            .map_err(|_| Fault::Damaged)?;
        let decimals = Currency::parse(&goal.currency)
            .map_err(|_| Fault::Damaged)?
            .decimals();
        let mut days = Vec::new();
        let series = first.series(jiff::Span::new().days(1));
        for day in series.take_while(|d| *d <= through).take(DAYS_AT_ONCE) {
            let notice = settings.rate_notice_days;
            let terms = terms_on(&settings.terms, &goal.product, day, told, notice);
            let Some(terms) = terms.filter(|t| !t.islamic) else {
                continue;
            };
            let Ok(balance) = self.outside.closing_balance(pot, day).await else {
                break;
            };
            let units = balance.minor_units();
            let accrued = accrue(units, decimals, terms, day).ok_or(Fault::Damaged)?;
            let holds = |t: &&crate::Tier| t.from <= units && t.to.is_none_or(|to| units < to);
            let tier = terms
                .tiers
                .iter()
                .find(holds)
                .or_else(|| terms.tiers.first());
            let tier = tier.ok_or(Fault::Damaged)?;
            days.push(
                json!({"subject_id": goal.id, "business_date": day.to_string(),
                "balance": units, "decimals": decimals, "terms_version": terms.version,
                "tier_code": tier.code, "rate_ppm": tier.rate_ppm,
                "accrued": accrued.to_string()}),
            );
        }
        Ok(days)
    }

    async fn store_days(
        &self,
        ctx: &mut Context,
        days: Vec<serde_json::Value>,
    ) -> Result<(), Fault> {
        if days.is_empty() {
            return Ok(());
        }
        let days = json!(days).to_string();
        self.boundaries
            .step_boundary(Boundary::new("Interest", "note_days", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.Interest"), |tx| {
            let days = &days;
            Box::pin(async move {
                tx.optional::<NoteDays>((&**days,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn claim_posting(
        &self,
        ctx: &mut Context,
        goal: &Earning,
        to: Date,
        period: &str,
    ) -> Result<(), Fault> {
        let id = row(&goal.id).ok_or(Fault::Damaged)?;
        let (totals, _) = self.totals(ctx, id, to).await?;
        let settings = self.outside.settings();
        let Some(terms) = settings.current(&goal.product, to).filter(|t| !t.islamic) else {
            return Ok(());
        };
        let accrued: i128 = totals.accrued.parse().map_err(|_| Fault::Damaged)?;
        let due = posting(accrued, totals.posted, totals.decimals, terms.tax_ppm);
        let Some(due) = due.map_err(|_| Fault::Damaged)? else {
            return Ok(());
        };
        let fresh = fresh_id(&*self.clock, &*self.random);
        let to = to.to_string();
        self.boundaries
            .step_boundary(Boundary::new("Interest", "claim", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.Interest"), |tx| {
            let to = &to;
            Box::pin(async move {
                let params = (fresh, id, period, to.as_str(), due.gross, due.tax);
                tx.optional::<ClaimPosting>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Sends every claimed posting: the outcome is asked first, so none is paid twice. One
    /// whose pot cannot receive waits.
    async fn send_postings(&self, ctx: &mut Context, only: Option<RowId>) -> Result<(), Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenPostings>((only,)).await?) })
            })
            .await?;
        for (text,) in &rows {
            self.send_posting(ctx, read_row(text)?).await?;
        }
        Ok(())
    }

    async fn send_posting(&self, ctx: &mut Context, claimed: Claimed) -> Result<(), Fault> {
        let id = row(&claimed.id).ok_or(Fault::Damaged)?;
        let subject = row(&claimed.subject_id).ok_or(Fault::Damaged)?;
        let subject_id =
            kit_ids::SavingsId::from_bytes(*subject.as_bytes()).map_err(|_| Fault::Damaged)?;
        let pot = row(&claimed.pot).ok_or(Fault::Damaged)?;
        let pot = kit_ids::WalletId::from_bytes(*pot.as_bytes()).map_err(|_| Fault::Damaged)?;
        let currency = Currency::parse(&claimed.currency).map_err(|_| Fault::Damaged)?;
        let money = |units| Money::new(currency, units);
        let key = format!("interest:{}", uuid_text(*id.as_bytes()));
        let Ok(known) = self.outside.outcome(&key).await else {
            return Ok(());
        };
        let moved = if let Some(moved) = known {
            moved
        } else {
            let receives = self.outside.wallet(pot).await;
            if !receives.is_ok_and(|w| w.is_some_and(|w| w.can_receive)) {
                return Ok(());
            }
            let transfer = Transfer {
                key,
                kind: MoveKind::Interest,
                from: None,
                to: Some(pot),
                object: subject_id,
                group: None,
                amount: money(0),
                interest: money(claimed.gross),
                tax: money(claimed.tax),
            };
            self.boundaries.step_boundary(Boundary::new(
                "Interest",
                "submit",
                Moment::BeforeSending,
            ));
            let Ok(moved) = self.outside.submit(&transfer).await else {
                return Ok(());
            };
            moved
        };
        let movement = match moved {
            Moved::Done(movement) => Some(rid!(movement)),
            Moved::Refused | Moved::Stopped => None,
        };
        let event = SavingsInterestPosted {
            party_ids: whose_now(ctx, rid!(subject_id)).await?,
            subject_id: EntityRef::parse(&subject_id.to_string()).map_err(|_| Fault::Damaged)?,
            gross: money(claimed.gross),
            tax: money(claimed.tax),
            net: money(claimed.net),
        };
        self.boundaries
            .step_boundary(Boundary::new("Interest", "finish", Moment::BeforeStoring));
        ctx.transaction_boxed(Cause::operation("savings.Interest"), |tx| {
            let event = event.clone();
            Box::pin(async move {
                let done = tx.optional::<FinishPosting>((id, movement)).await?;
                if movement.is_some() && done.is_some_and(|(word,)| word == "DONE") {
                    tell(tx, subject_id, SavingsEvent::InterestPosted(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
