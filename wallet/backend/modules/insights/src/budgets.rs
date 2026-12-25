// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `insight.SetBudget`, `DeleteBudget` and `ListBudgets`.

use jiff::civil::Date;
use kit_contract::Admitted;
use kit_db::{Context, Tx};

use crate::bounds::{one_more, whole};
use crate::budget_data::{Row, figures, refresh, view, window};
use crate::category::{exists, is_main};
use crate::gate::require;
use crate::gate::whole_history;
use crate::module::session_party;
use crate::once::Once;
use crate::queries::{
    AddBudget, Budgets, ChangeBudget, FindBudget, LiveBudgets, Overlapping, Periods, Spent,
};
use crate::{
    DeleteBudgetRequest, DeleteBudgetResponse, Fault, InsightBudget, InsightError, InsightModule,
    InsightPeriod, InsightState, ListBudgetsResponse, SetBudgetRequest, SetBudgetResponse, op,
};

/// What a request asks a budget to be, checked.
struct Wanted {
    category: String,
    currency: &'static str,
    amount: i64,
    start_day: i16,
    own: Option<(String, String)>,
}

fn wanted(request: &SetBudgetRequest, today: Date) -> Result<Wanted, Fault> {
    let category = request.category.as_ref().map(kit_contract::Code::as_str);
    let category = category.unwrap_or("total");
    let spending =
        |c: &str| (exists(c) || is_main(c)) && c != "income" && !c.starts_with("income.");
    if category != "total" && !spending(category) {
        return Err(Fault::invalid("category"));
    }
    let amount = request.amount.minor_units();
    if amount <= 0 {
        return Err(Fault::invalid("amount"));
    }
    let custom = request.period == InsightPeriod::Custom;
    let own = match (&request.from_date, &request.to_date) {
        (Some(from), Some(to)) if custom => {
            let (from, to) = (from.to_string(), to.to_string());
            let (first, last) = (crate::calendar::date(&from)?, crate::calendar::date(&to)?);
            let last_allowed = crate::calendar::add_months(today, 24)?;
            if first > last || last < today || last > last_allowed || first < today.first_of_month()
            {
                return Err(Fault::invalid("to_date"));
            }
            Some((from, to))
        }
        (None, None) if !custom => None,
        _ => return Err(Fault::invalid("from_date")),
    };
    let start_day = request.start_day.unwrap_or(1);
    if !(1..=28).contains(&start_day) || (custom && request.start_day.is_some()) {
        return Err(Fault::invalid("start_day"));
    }
    Ok(Wanted {
        category: category.to_owned(),
        currency: request.amount.currency().code(),
        amount,
        start_day: i16::try_from(start_day).map_err(|_| Fault::invalid("start_day"))?,
        own,
    })
}

impl InsightModule {
    fn conflict(&self) -> Fault {
        InsightError::BudgetConflict {
            largest: self.settings.max_budgets,
        }
        .into()
    }

    /// Refuses a second active budget for the same category, currency and time.
    async fn free(
        &self,
        tx: &mut Tx<'_>,
        party: &str,
        wanted: &Wanted,
        except: &str,
        from: &str,
    ) -> Result<(), Fault> {
        let (from, to) = match &wanted.own {
            Some((first, last)) => (first.as_str(), Some(last.as_str())),
            None => (from, None),
        };
        let params = (party, &*wanted.category, wanted.currency, except, from, to);
        match tx.optional::<Overlapping>(params).await? {
            Some((0,)) => Ok(()),
            _ => Err(self.conflict()),
        }
    }

    async fn create(
        &self,
        tx: &mut Tx<'_>,
        (party, number): (&str, i64),
        request: &SetBudgetRequest,
    ) -> Result<String, Fault> {
        let today = self.today()?;
        if request.etag.is_some() {
            return Err(Fault::invalid("etag"));
        }
        let wanted = wanted(request, today)?;
        let live = tx.optional::<LiveBudgets>((party,)).await?;
        let live = live.ok_or(Fault::Damaged("count"))?.0;
        if live >= i64::from(self.settings.max_budgets) {
            return Err(self.conflict());
        }
        let today = today.to_string();
        if !request.paused {
            let none = "";
            self.free(tx, party, &wanted, none, &today).await?;
        }
        let params = (
            party,
            number,
            &*wanted.category,
            wanted.currency,
            wanted.amount,
            if wanted.own.is_some() {
                "custom"
            } else {
                "month"
            },
            wanted.start_day,
            wanted.own.as_ref().map(|own| own.0.as_str()),
            wanted.own.as_ref().map(|own| own.1.as_str()),
            request.carry_over,
            if request.paused { "paused" } else { "active" },
            &*today,
        );
        let added = tx.optional::<AddBudget>(params).await?;
        Ok(added.ok_or(Fault::Damaged("budget"))?.0)
    }

    /// The stored budget of this person, in the version that the caller has read.
    async fn held_budget(
        &self,
        tx: &mut Tx<'_>,
        party: &str,
        id: &str,
        version: Option<&str>,
    ) -> Result<Row, Fault> {
        // A budget of somebody else looks like one that does not exist.
        let row = tx.optional::<FindBudget>((party, id)).await?;
        let row = row.ok_or_else(Fault::not_found)?;
        if version != Some(row.11.to_string().as_str()) || row.9 == "ended" {
            return Err(Fault::changed());
        }
        Ok(row)
    }

    async fn change(
        &self,
        tx: &mut Tx<'_>,
        party: &str,
        id: &str,
        request: &SetBudgetRequest,
    ) -> Result<(), Fault> {
        let version = request.etag.as_ref().map(kit_contract::Code::as_str);
        let row = self.held_budget(tx, party, id, version).await?;
        let category = request.category.as_ref().map(kit_contract::Code::as_str);
        let custom = request.period == InsightPeriod::Custom;
        let same_day = |text: Option<String>, stored: &Option<String>| {
            text.is_none_or(|text| stored.as_deref() == Some(text.as_str()))
        };
        // Category, currency and time are fixed; only amount, carry over and pause change.
        if category.unwrap_or("total") != row.1
            || request.amount.currency().code() != row.2
            || custom != (row.4 == "custom")
            || request
                .start_day
                .is_some_and(|d| i64::from(d) != i64::from(row.5))
            || !same_day(request.from_date.map(|d| d.to_string()), &row.6)
            || !same_day(request.to_date.map(|d| d.to_string()), &row.7)
        {
            return Err(Fault::invalid("budget"));
        }
        let amount = request.amount.minor_units();
        if amount <= 0 {
            return Err(Fault::invalid("amount"));
        }
        if !request.paused {
            let wanted = Wanted {
                category: row.1.clone(),
                currency: request.amount.currency().code(),
                amount,
                start_day: row.5,
                own: row.6.clone().zip(row.7.clone()),
            };
            self.free(tx, party, &wanted, id, &row.10).await?;
        }
        let state = if request.paused { "paused" } else { "active" };
        let params = (party, id, amount, request.carry_over, state);
        tx.run::<ChangeBudget>(params).await?;
        Ok(())
    }

    async fn budget_now(
        &self,
        tx: &mut Tx<'_>,
        party: &str,
        id: &str,
    ) -> Result<InsightBudget, Fault> {
        let today = self.today()?;
        let row = tx.optional::<FindBudget>((party, id)).await?;
        let row = row.ok_or(Fault::Damaged("budget"))?;
        let stored = tx.all::<Periods>((party,)).await?;
        let (from, to) = window(today)?;
        let bound = self.settings.sum_rows;
        let spent = tx
            .all::<Spent>((party, &from, &to, one_more(bound)))
            .await?;
        let spent = whole(spent, bound)?;
        view(&row, &figures(&row, &stored, &spent, today)?, today)
    }

    pub(crate) async fn put_budget(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetBudget>,
        request: &SetBudgetRequest,
    ) -> Result<SetBudgetResponse, Fault> {
        let party = session_party(admitted)?;
        let number = self.gate_change("insight.SetBudget", tx, party).await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let person = party.to_string();
        let id = match &request.budget_id {
            Some(id) => {
                self.change(tx, &person, id.as_str(), request).await?;
                id.as_str().to_owned()
            }
            None => self.create(tx, (&person, number), request).await?,
        };
        let bound = self.settings.sum_rows;
        refresh(tx, party, number, self.today()?, bound).await?;
        if !whole_history(tx, &person).await? {
            return Err(InsightError::NotReady.into());
        }
        self.boundaries.step_boundary(kit_flow::Boundary::new(
            "insight.SetBudget",
            "store",
            kit_flow::Moment::BeforeChange,
        ));
        let answer = SetBudgetResponse {
            budget: self.budget_now(tx, &person, &id).await?,
        };
        once.keep(tx, (&person, number), &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn end_budget(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DeleteBudget>,
        request: &DeleteBudgetRequest,
    ) -> Result<DeleteBudgetResponse, Fault> {
        let party = session_party(admitted)?;
        let number = self.gate_change("insight.DeleteBudget", tx, party).await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let person = party.to_string();
        let id = request.budget_id.as_str();
        let row = self
            .held_budget(tx, &person, id, Some(request.etag.as_str()))
            .await?;
        let params = (&*person, id, row.3, row.8, "ended");
        tx.run::<ChangeBudget>(params).await?;
        if !whole_history(tx, &person).await? {
            return Err(InsightError::NotReady.into());
        }
        self.boundaries.step_boundary(kit_flow::Boundary::new(
            "insight.DeleteBudget",
            "store",
            kit_flow::Moment::BeforeChange,
        ));
        let answer = DeleteBudgetResponse {
            budget: self.budget_now(tx, &person, id).await?,
        };
        once.keep(tx, (&person, number), &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn budgets(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListBudgets>,
    ) -> Result<ListBudgetsResponse, Fault> {
        let party = session_party(admitted)?;
        let person = party.to_string();
        let standing = self.standing("insight.ListBudgets", party).await;
        let found = self.analysis(ctx, &person).await?;
        require(&found, standing)?;
        let today = self.today()?;
        let (from, to) = window(today)?;
        let bound = self.settings.sum_rows;
        let (rows, stored, spent) = ctx
            .read_boxed(|rx| {
                let (person, from, to) = (person.clone(), from.clone(), to.clone());
                Box::pin(async move {
                    let rows = rx.all::<Budgets>((&person,)).await?;
                    let stored = rx.all::<Periods>((&person,)).await?;
                    let spent = rx
                        .all::<Spent>((&person, &from, &to, one_more(bound)))
                        .await?;
                    Ok::<_, Fault>((rows, stored, spent))
                })
            })
            .await?;
        // While the history is read, what was spent is not yet whole.
        if !rows.is_empty() && found.state != InsightState::Ready {
            return Err(InsightError::NotReady.into());
        }
        let spent = whole(spent, bound)?;
        let budgets = rows
            .iter()
            .map(|row| view(row, &figures(row, &stored, &spent, today)?, today))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ListBudgetsResponse { budgets })
    }
}
