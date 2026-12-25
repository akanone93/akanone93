// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `insight.GetForecast`, the daily renewal with its warning (`INS-045`) and the comparison of
//! forecasts with real balances (`INS-046`).

use std::collections::BTreeSet;

use jiff::civil::Date;
use kit_contract::{Admitted, Code, EntityRef};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartyId};
use kit_money::{Currency, Money};

use crate::calendar::date;
use crate::entries::{day, money};
use crate::gate::{Standing, hold, require};
use crate::module::{instant, session_party};
use crate::outlook::{Ask, Outlook};
use crate::project::Day;
use crate::queries::{
    AddWarning, CompareForecast, DropForecasts, ForecastErrors, LastForecast, SaveForecast,
    StopRecurring, Warned,
};
use crate::recurring::add_days;
use crate::{
    Balance, Fault, GetForecastRequest, GetForecastResponse, InsightBalanceWarning, InsightError,
    InsightEvent, InsightForecastDay, InsightModule, InsightState, OwnAccount, op,
};

/// The accounts that one person can have forecasts for; more are refused.
const ACCOUNTS: usize = 50;

fn response(
    days: Vec<InsightForecastDay>,
    missing: &BTreeSet<&'static str>,
    made_at: Instant,
    from: Option<Date>,
) -> Result<GetForecastResponse, Fault> {
    let missing = missing
        .iter()
        .map(|name| Code::parse(name).map_err(|_| Fault::Damaged("code")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(GetForecastResponse {
        days,
        incomplete: !missing.is_empty(),
        made_at,
        missing,
        available_from: from.map(|from| day(&from.to_string())).transpose()?,
    })
}

fn one(today: Date, ahead: usize, currency: &str, of: Day) -> Result<InsightForecastDay, Fault> {
    let ahead = i64::try_from(ahead).map_err(|_| Fault::Damaged("day"))?;
    Ok(InsightForecastDay {
        date: day(&add_days(today, ahead.saturating_add(1))?.to_string())?,
        expected: money(currency, of.expected)?,
        low: money(currency, of.low)?,
        high: money(currency, of.high)?,
    })
}

/// One renewal of one account under a consent.
struct Renewal {
    party: PartyId,
    number: i64,
    account: String,
    balance: Balance,
    today: Date,
    low: i64,
    made_at: String,
}

/// Stores the forecast, keeps the real balance beside older ones and warns, in one commit.
async fn store(
    tx: &mut Tx<'_>,
    of: &Renewal,
    made: Option<&(Vec<Day>, bool)>,
) -> Result<(), Fault> {
    let id = of.party.to_string();
    hold(tx, &id, of.number).await?;
    let today = of.today.to_string();
    let currency = of.balance.amount.currency().code();
    if of.balance.current {
        let real = of.balance.amount.minor_units();
        let params = (&*id, &*of.account, real, &*today, currency);
        tx.run::<CompareForecast>(params).await?;
    }
    let Some((days, incomplete)) = made else {
        return Ok(());
    };
    let column = |of: fn(&Day) -> i64| days.iter().map(of).collect::<Vec<i64>>();
    let (expected, low, high) = (
        column(|d| d.expected),
        column(|d| d.low),
        column(|d| d.high),
    );
    let params = (
        &*id,
        &*of.account,
        &*today,
        of.number,
        currency,
        &*of.made_at,
        *incomplete,
        &expected[..],
        &low[..],
        &high[..],
    );
    tx.run::<SaveForecast>(params).await?;
    if *incomplete {
        return Ok(());
    }
    warn(tx, of, days).await
}

/// `insight.balanceWarning` for the first day at least two days ahead on which the balance is
/// expected below the level, at most once for an account in seven days.
async fn warn(tx: &mut Tx<'_>, of: &Renewal, days: &[Day]) -> Result<(), Fault> {
    let below = days
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, day)| day.expected < of.low);
    let Some((ahead, expected)) = below else {
        return Ok(());
    };
    let id = of.party.to_string();
    let today = of.today.to_string();
    let warned = tx.optional::<Warned>((&id, &of.account, &today)).await?;
    if warned.is_none_or(|row| row.0 != 0) {
        return Ok(());
    }
    let currency = of.balance.amount.currency().code();
    let shown = one(of.today, ahead, currency, *expected)?;
    let on = shown.date.to_string();
    let params = (&*id, &*of.account, &*today, &*on, of.number);
    tx.run::<AddWarning>(params).await?;
    let event = InsightEvent::BalanceWarning(InsightBalanceWarning {
        party_id: of.party,
        account_id: EntityRef::parse(&of.account).map_err(|_| Fault::Damaged("account"))?,
        date: shown.date,
        expected_amount: shown.expected,
    });
    kit_events::write(tx, &id, &event).await?;
    Ok(())
}

impl InsightModule {
    fn low_balance(&self, currency: Currency) -> i64 {
        let set = self.settings.low_balance.iter();
        set.filter(|low| low.currency() == currency)
            .map(|low| low.minor_units())
            .next()
            .unwrap_or(0)
    }

    async fn accounts(&self, flow: &'static str, party: PartyId) -> Result<Vec<OwnAccount>, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(flow, "accounts", Moment::BeforeChange));
        let accounts = self.in_time(self.others.accounts(party)).await?;
        if accounts.len() > ACCOUNTS {
            return Err(Fault::TooMany);
        }
        Ok(accounts)
    }

    /// The daily job and the step after new entries: forecasts every account of the person,
    /// stores them and warns. Series without an entry for two intervals stop here.
    ///
    /// # Errors
    /// No consent, not ready, a part that did not answer or the database.
    pub async fn renew(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        let standing = self.standing("insight.Forecast", party).await;
        let id = party.to_string();
        let found = self.analysis(ctx, &id).await?;
        let number = require(&found, standing)?;
        if found.state != InsightState::Ready {
            return Err(InsightError::NotReady.into());
        }
        let today = self.today()?;
        self.offer_tip(ctx, (party, number), today).await?;
        let accounts = self.accounts("insight.Forecast", party).await?;
        self.tidy(ctx, party, number, today).await?;
        for account in accounts {
            let Some(balance) = account.balance else {
                continue;
            };
            let ask = Ask {
                flow: "insight.Forecast",
                party,
                account: &account.id,
                balance: balance.amount,
                today,
            };
            let made = match self.outlook(ctx, ask).await? {
                Outlook::Soon(_) => None,
                Outlook::Made(days, missing) => {
                    Some((days, !missing.is_empty() || !balance.current))
                }
            };
            let of = Renewal {
                party,
                number,
                account: account.id.clone(),
                balance,
                today,
                low: self.low_balance(balance.amount.currency()),
                made_at: self.clock.now().to_string(),
            };
            // The consent may have ended while the figures were gathered.
            if self.standing("insight.Forecast", party).await != standing {
                return Err(Fault::no_consent());
            }
            self.save(ctx, of, made).await?;
        }
        Ok(())
    }

    async fn tidy(
        &self,
        ctx: &mut Context,
        party: PartyId,
        number: i64,
        today: Date,
    ) -> Result<(), Fault> {
        let tolerance = i32::try_from(self.settings.interval_tolerance_days)
            .map_err(|_| Fault::Damaged("setting"))?;
        self.boundaries.step_boundary(Boundary::new(
            "insight.Forecast",
            "tidy",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("insight.Forecast"), |tx| {
            Box::pin(async move {
                let (id, today) = (party.to_string(), today.to_string());
                hold(tx, &id, number).await?;
                tx.run::<StopRecurring>((&id, &today, tolerance)).await?;
                tx.optional::<DropForecasts>((&id, &today)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn save(
        &self,
        ctx: &mut Context,
        of: Renewal,
        made: Option<(Vec<Day>, bool)>,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "insight.Forecast",
            "store",
            Moment::BeforeChange,
        ));
        let of = std::sync::Arc::new((of, made));
        ctx.transaction_boxed(Cause::operation("insight.Forecast"), |tx| {
            let of = of.clone();
            Box::pin(async move { store(tx, &of.0, of.1.as_ref()).await })
        })
        .await?;
        self.boundaries.step_boundary(Boundary::new(
            "insight.Forecast",
            "store",
            Moment::AfterChange,
        ));
        Ok(())
    }

    /// The last stored forecast, marked old, where the balance cannot be read now.
    async fn old(
        &self,
        ctx: &mut Context,
        party: PartyId,
        account: &str,
    ) -> Result<GetForecastResponse, Fault> {
        let (person, account) = (party.to_string(), account.to_owned());
        let rows = ctx
            .read_boxed(|rx| {
                let (person, account) = (person.clone(), account.clone());
                Box::pin(async move {
                    Ok::<_, Fault>(rx.all::<LastForecast>((&person, &account)).await?)
                })
            })
            .await?;
        let Some(first) = rows.first() else {
            return Err(Fault::General(GeneralError::DependencyUnavailable {
                after: std::time::Duration::from_secs(1),
            }));
        };
        let (made_on, made_at) = (date(&first.0)?, instant(&first.2)?);
        let days = rows
            .iter()
            .enumerate()
            .map(|(ahead, row)| {
                let of = Day {
                    expected: row.3,
                    low: row.4,
                    high: row.5,
                };
                one(made_on, ahead, &row.1, of)
            })
            .collect::<Result<_, _>>()?;
        response(days, &BTreeSet::from(["balance"]), made_at, None)
    }

    pub(crate) async fn forecast(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetForecast>,
        request: &GetForecastRequest,
    ) -> Result<GetForecastResponse, Fault> {
        const FLOW: &str = "insight.GetForecast";
        let party = session_party(admitted)?;
        let standing = self.standing(FLOW, party).await;
        let found = self.analysis(ctx, &party.to_string()).await?;
        let number = require(&found, standing)?;
        if found.state != InsightState::Ready {
            return Err(InsightError::NotReady.into());
        }
        let asked = request.account_id.as_str();
        let Ok(accounts) = self.accounts(FLOW, party).await else {
            return self.old(ctx, party, asked).await;
        };
        // An account of somebody else looks like one that does not exist.
        let account = accounts.into_iter().find(|a| a.id == asked);
        let account = account.ok_or_else(Fault::not_found)?;
        let Some(balance) = account.balance else {
            return self.old(ctx, party, asked).await;
        };
        let today = self.today()?;
        let ask = Ask {
            flow: FLOW,
            party,
            account: asked,
            balance: balance.amount,
            today,
        };
        let outlook = self.outlook(ctx, ask).await?;
        // The consent may have ended while the figures were gathered.
        let now = self.standing(FLOW, party).await;
        let found = self.analysis(ctx, &party.to_string()).await?;
        if now == Standing::Refused || require(&found, now)? != number {
            return Err(Fault::no_consent());
        }
        let currency = balance.amount.currency().code();
        match outlook {
            Outlook::Soon(from) => {
                response(Vec::new(), &BTreeSet::new(), self.clock.now(), Some(from))
            }
            Outlook::Made(days, mut missing) => {
                if !balance.current {
                    missing.insert("balance");
                }
                let days = days
                    .into_iter()
                    .enumerate()
                    .map(|(ahead, of)| one(today, ahead, currency, of))
                    .collect::<Result<_, _>>()?;
                response(days, &missing, self.clock.now(), None)
            }
        }
    }

    /// The median errors of the forecasts that were compared in the last week, by currency:
    /// amount and share of the balance in millionths.
    pub(crate) async fn errors(&self, ctx: &mut Context) -> Result<Vec<(Money, i64)>, Fault> {
        let today = self.today()?.to_string();
        let rows = ctx
            .read_boxed(|rx| {
                let today = today.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ForecastErrors>((&today,)).await?) })
            })
            .await?;
        rows.into_iter()
            .map(|(currency, error, share)| Ok((money(&currency, error)?, share)))
            .collect()
    }

    /// The weekly job: tells staff where the median error is above `insight.forecastAlert`.
    /// Answers how many currencies were reported.
    ///
    /// # Errors
    /// The figures could not be read, or staff could not be told.
    pub async fn check_forecasts(&self, ctx: &mut Context) -> Result<u32, Fault> {
        let limit = i64::from(self.settings.forecast_alert_percent).saturating_mul(10_000);
        let mut told = 0_u32;
        for (median, share) in self.errors(ctx).await? {
            if share <= limit {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "insight.CheckForecasts",
                "alert",
                Moment::BeforeChange,
            ));
            let answer = self.others.forecast_off(median.currency(), median);
            self.in_time(answer).await?;
            told = told.saturating_add(1);
        }
        Ok(told)
    }
}
