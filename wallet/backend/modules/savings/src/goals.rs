// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Goals: created with a pot, changed, closed and read (`SAV-001`, `SAV-010`, `SAV-013`).

use jiff::{ToSpan, civil::Date};
use kit_contract::Admitted;
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, PrivateTextId, SavingsId, WalletId};
use kit_money::{Currency, Money};
use serde::Deserialize;

use crate::common::{Once, calendar, date, id, person, read_row, rid};
use crate::fault::{Fault, NOT_FOUND};
use crate::ports::{Outside, WalletFacts};
use crate::queries::{ChangeGoal, CloseGoal as CloseRow, GoalById, GoalsOf, NewGoal, SetPot};
use crate::tell::{SavingsEvent, tell};
use crate::{
    CreateGoalRequest, CreateGoalResponse, ListGoalsRequest, ListGoalsResponse, SavingsError,
    SavingsGoal, SavingsGoalCreated, SavingsGoalState, SavingsModule, SavingsProtection,
    UpdateGoalRequest, op,
};

/// A goal as the database holds it.
#[derive(Deserialize)]
pub(crate) struct Goal {
    pub(crate) id: String,
    pub(crate) owner_party: String,
    pub(crate) controller_party: Option<String>,
    pub(crate) pot_wallet: Option<String>,
    name_ref: String,
    picture_code: String,
    pub(crate) currency: String,
    pub(crate) target: i64,
    target_date: Option<String>,
    pub(crate) floor: i64,
    pub(crate) lock_until: Option<String>,
    pub(crate) lock_on_target: bool,
    exit_requested: Option<String>,
    exit_allowed: Option<String>,
    /// Whether the emergency delay is over, by the clock of the database.
    pub(crate) exit_open: bool,
    pub(crate) product_code: String,
    terms_version: u32,
    pub(crate) state: String,
    pub(crate) reached: bool,
    created: String,
}

impl Goal {
    pub(crate) fn id(&self) -> Result<SavingsId, Fault> {
        id!(SavingsId, &self.id)
    }

    pub(crate) fn owner(&self) -> Result<PartyId, Fault> {
        id!(PartyId, &self.owner_party)
    }

    pub(crate) fn controller(&self) -> Result<Option<PartyId>, Fault> {
        self.controller_party
            .as_deref()
            .map(|p| id!(PartyId, p))
            .transpose()
    }

    pub(crate) fn pot(&self) -> Result<WalletId, Fault> {
        let pot = self.pot_wallet.as_deref().ok_or(NOT_FOUND)?;
        id!(WalletId, pot)
    }

    pub(crate) fn money(&self, units: i64) -> Result<Money, Fault> {
        let currency = Currency::parse(&self.currency).map_err(|_| Fault::Damaged)?;
        Ok(Money::new(currency, units))
    }

    /// Whether money may not be taken out on this date.
    pub(crate) fn locked(&self, today: Date) -> Result<bool, Fault> {
        let by_date = self.lock_until.as_deref().map(date).transpose()?;
        let by_date = by_date.is_some_and(|until| today < until);
        Ok((by_date || self.lock_on_target && !self.reached) && !self.exit_open)
    }
}

/// The goal with this ID, locked for the rest of the transaction.
pub(crate) async fn load(tx: &mut Tx<'_>, goal: RowId) -> Result<Goal, Fault> {
    let found = tx.optional::<GoalById>((goal,)).await?;
    let (text,) = found.ok_or(NOT_FOUND)?;
    read_row(&text)
}

impl<O: Outside> SavingsModule<O> {
    /// The goal as this person may see it: the owner or the controller.
    pub(crate) async fn seen(&self, ctx: &mut Context, goal: SavingsId) -> Result<Goal, Fault> {
        let goal = rid!(goal);
        ctx.read_boxed(|rx| {
            Box::pin(async move {
                let found = rx.optional::<GoalById>((goal,)).await?;
                let (text,) = found.ok_or(NOT_FOUND)?;
                read_row(&text)
            })
        })
        .await
    }

    /// The goal that this person may change: of a child only the guardian, checked again.
    pub(crate) async fn mine(
        &self,
        ctx: &mut Context,
        goal: SavingsId,
        party: PartyId,
    ) -> Result<Goal, Fault> {
        let found = self.seen(ctx, goal).await?;
        match found.controller()? {
            None if found.owner()? == party => Ok(found),
            Some(guardian) if guardian == party => {
                if self.outside.may_act(party, found.owner()?).await? {
                    Ok(found)
                } else {
                    Err(NOT_FOUND)
                }
            }
            _ => Err(NOT_FOUND),
        }
    }

    pub(crate) async fn facts(&self, wallet: WalletId) -> Result<WalletFacts, Fault> {
        self.outside.wallet(wallet).await?.ok_or(NOT_FOUND)
    }

    /// The goal as an answer, with its balance.
    pub(crate) async fn shown(&self, goal: &Goal, net: i64) -> Result<SavingsGoal, Fault> {
        let balance = match goal.pot_wallet {
            Some(_) if goal.state != "closed" => self.facts(goal.pot()?).await?.booked,
            _ => goal.money(0)?,
        };
        let today = self.outside.today();
        let window = self.outside.settings().forecast_window_days;
        let month = forecast(goal.target, balance.minor_units(), net, window, today);
        let optional = |d: &Option<String>| d.as_deref().map(date).transpose();
        let instant = |t: &Option<String>| {
            let parsed = t.as_deref().map(kit_ids::Instant::parse).transpose();
            parsed.map_err(|_| Fault::Damaged)
        };
        Ok(SavingsGoal {
            id: goal.id()?,
            owner_party_id: goal.owner()?,
            controller_party_id: goal.controller()?,
            pot_wallet_id: goal.pot()?,
            name_ref: id!(PrivateTextId, &goal.name_ref)?,
            picture_code: code(&goal.picture_code)?,
            target: goal.money(goal.target)?,
            target_date: optional(&goal.target_date)?.map(calendar).transpose()?,
            floor: goal.money(goal.floor)?,
            lock_until: optional(&goal.lock_until)?.map(calendar).transpose()?,
            lock_until_target: goal.lock_on_target,
            exit_requested_at: instant(&goal.exit_requested)?,
            exit_available_at: instant(&goal.exit_allowed)?,
            product_code: code(&goal.product_code)?,
            terms_version: goal.terms_version,
            state: state(&goal.state)?,
            balance,
            forecast_month: month.map(calendar).transpose()?,
            protection: self.protection(&goal.product_code)?,
            created_at: kit_ids::Instant::parse(&goal.created).map_err(|_| Fault::Damaged)?,
        })
    }

    /// The protection text of a product (`SAV-039`); without one nothing is protected.
    pub(crate) fn protection(&self, product: &str) -> Result<SavingsProtection, Fault> {
        let settings = self.outside.settings();
        let terms = settings.current(product, self.outside.today());
        let found = terms.and_then(|t| t.protection.clone());
        let (text, protected, limit) = match found {
            Some(p) => (p.text_code, p.limit.is_some(), p.limit),
            None => ("no_protection".to_owned(), false, None),
        };
        Ok(SavingsProtection {
            text_code: code(&text)?,
            protected,
            limit,
        })
    }

    pub(crate) async fn create_goal_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateGoal>,
        request: CreateGoalRequest,
    ) -> Result<CreateGoalResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        let party = person(admitted)?;
        let (owner, controller) = match request.holder_party_id {
            Some(holder) if holder != party => {
                if !self.outside.may_act(party, holder).await? {
                    return Err(NOT_FOUND);
                }
                (holder, Some(party))
            }
            _ => (party, None),
        };
        let row = self.new_goal_row(&request)?;
        let goal = match self.insert_goal(ctx, &once, row, owner, controller).await? {
            Ok(answer) => return Ok(answer),
            Err(goal) => goal,
        };
        let id = goal.id()?;
        let currency = request.target.currency();
        self.boundaries.step_boundary(Boundary::new(
            "CreateGoal",
            "open_pot",
            Moment::BeforeSending,
        ));
        let opened = self.outside.open_pot(id, owner, currency).await;
        let pot = opened.map_err(|_| Fault::Pending(id))?;
        self.boundaries.step_boundary(Boundary::new(
            "CreateGoal",
            "open_pot",
            Moment::BeforeStoring,
        ));
        self.finish_goal(ctx, &once, id, pot).await
    }

    /// Checks what can be checked before anything is written.
    fn new_goal_row(&self, request: &CreateGoalRequest) -> Result<NewRow, Fault> {
        let target = request.target;
        let today = self.outside.today();
        let floor = request
            .floor
            .unwrap_or_else(|| Money::new(target.currency(), 0));
        let lock = request
            .lock_until
            .map(|d| date(&d.to_string()))
            .transpose()?;
        let bad_floor = floor.currency() != target.currency() || floor.minor_units() < 0;
        let bad_lock =
            lock.is_some_and(|until| until <= today) || lock.is_some() && request.lock_until_target;
        if target.minor_units() <= 0 || bad_floor || bad_lock {
            return Err(GeneralError::NotAllowed.into());
        }
        let settings = self.outside.settings();
        let product = request.product_code.as_str();
        let terms = settings.current(product, today);
        let terms = terms.filter(|t| t.currency == target.currency());
        let terms = terms.ok_or(SavingsError::TermsNotAvailable)?;
        Ok(NewRow {
            request: request.clone(),
            floor: floor.minor_units(),
            version: terms.version,
            max: settings.max_goals,
        })
    }

    /// The first transaction: the answer of an earlier call, or the goal without its pot.
    async fn insert_goal(
        &self,
        ctx: &mut Context,
        once: &Once,
        row: NewRow,
        owner: PartyId,
        controller: Option<PartyId>,
    ) -> Result<Result<CreateGoalResponse, Goal>, Fault> {
        let fresh = rid!(SavingsId::new(&*self.clock, &*self.random));
        self.boundaries.step_boundary(Boundary::new(
            "CreateGoal",
            "insert_goal",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.CreateGoal"), |tx| {
            let row = row.clone();
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(Ok(first));
                }
                let r = &row.request;
                let key = once.request_key();
                let target_date = r.target_date.map(|d| d.to_string());
                let lock = r.lock_until.map(|d| d.to_string());
                let terms = format!(
                    "{}|{}|{}",
                    r.target.currency().code(),
                    r.product_code.as_str(),
                    row.version
                );
                let found = tx
                    .optional::<NewGoal>((
                        fresh,
                        rid!(owner),
                        controller.map(|p| rid!(p)),
                        rid!(r.name_ref),
                        r.picture_code.as_str(),
                        &*terms,
                        r.target.minor_units(),
                        row.floor,
                        target_date.as_deref(),
                        lock.as_deref(),
                        r.lock_until_target,
                        &*key,
                        &*once.content,
                        i64::from(row.max),
                    ))
                    .await?;
                match found {
                    Some((word, goal)) => match (word.as_str(), goal) {
                        ("NEW" | "AGAIN", Some(goal)) => Ok(Err(load(tx, goal).await?)),
                        ("TOO_MANY", _) => Err(SavingsError::GoalCount.into()),
                        ("OTHER", _) => Err(GeneralError::KeyReused.into()),
                        _ => Err(Fault::Damaged),
                    },
                    None => Err(Fault::Damaged),
                }
            })
        })
        .await
    }

    /// The last transaction: the pot is set once, the answer kept, the event written.
    async fn finish_goal(
        &self,
        ctx: &mut Context,
        once: &Once,
        goal: SavingsId,
        pot: WalletId,
    ) -> Result<CreateGoalResponse, Fault> {
        self.boundaries
            .step_boundary(Boundary::new("CreateGoal", "set_pot", Moment::BeforeChange));
        let pot_facts = self.facts(pot).await?;
        let settings = self.outside.settings();
        ctx.transaction_boxed(Cause::operation("savings.CreateGoal"), |tx| {
            let settings = &settings;
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                let set = tx.run::<SetPot>((rid!(goal), rid!(pot))).await?;
                let row = load(tx, rid!(goal)).await?;
                let _ = settings;
                let shown = self.shown_with(&row, pot_facts.booked)?;
                if set > 0 {
                    let created = SavingsGoalCreated {
                        goal_id: goal,
                        amount: shown.target,
                    };
                    tell(tx, goal, SavingsEvent::GoalCreated(created)).await?;
                }
                let answer = CreateGoalResponse { goal: shown };
                once.keep(tx, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }

    pub(crate) async fn get_goal_flow(
        &self,
        ctx: &mut Context,
        party: Option<PartyId>,
        goal: SavingsId,
    ) -> Result<SavingsGoal, Fault> {
        let found = self.seen(ctx, goal).await?;
        if let Some(party) = party
            && found.owner()? != party
            && found.controller()? != Some(party)
        {
            return Err(NOT_FOUND);
        }
        if found.pot_wallet.is_none() {
            return Err(NOT_FOUND);
        }
        let net = self.net_saved(ctx, goal).await?;
        self.shown(&found, net).await
    }

    pub(crate) async fn list_goals_flow(
        &self,
        ctx: &mut Context,
        party: PartyId,
        request: ListGoalsRequest,
    ) -> Result<ListGoalsResponse, Fault> {
        let after = match &request.page_token {
            Some(token) => Some(SavingsId::parse(token.as_str()).map_err(|_| NOT_FOUND)?),
            None => None,
        };
        let after = after.map(|id| rid!(id));
        let size = request.page_size.unwrap_or(50).clamp(1, 100);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let limit = i64::from(size);
                    let rows = rx.all::<GoalsOf>((rid!(party), after, limit)).await?;
                    Ok::<_, Fault>(rows)
                })
            })
            .await?;
        let mut goals = Vec::new();
        for (text,) in &rows {
            let row: Goal = read_row(text)?;
            goals.push(self.shown(&row, 0).await?);
        }
        let full = u32::try_from(goals.len()).is_ok_and(|n| n == size);
        let last = goals.last().filter(|_| full);
        let next = last.map(|g| kit_contract::Token::parse(&g.id.to_string()));
        Ok(ListGoalsResponse {
            goals,
            next_page_token: next.transpose().map_err(|_| Fault::Damaged)?,
        })
    }

    /// Changes a goal; the database refuses a shorter lock and a changed closed goal.
    pub(crate) async fn update_goal_flow(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::UpdateGoal>,
        request: UpdateGoalRequest,
    ) -> Result<SavingsGoal, Fault> {
        let party = person(admitted)?;
        let goal = load(tx, rid!(request.goal_id)).await?;
        let guardian = goal.controller()?;
        if guardian.unwrap_or(goal.owner()?) != party || goal.state == "closed" {
            return Err(NOT_FOUND);
        }
        if guardian.is_some() && !self.outside.may_act(party, goal.owner()?).await? {
            return Err(NOT_FOUND);
        }
        let money = |m: Option<Money>| match m {
            Some(m) if m.currency().code() != goal.currency || m.minor_units() < 0 => {
                Err(Fault::General(GeneralError::NotAllowed))
            }
            m => Ok(m.map(Money::minor_units)),
        };
        let target = money(request.target)?;
        let floor = money(request.floor)?;
        let name = request.name_ref.map(|n| rid!(n));
        let target_date = request.target_date.map(|d| d.to_string());
        let lock = request.lock_until.map(|d| d.to_string());
        let found = tx
            .optional::<ChangeGoal>((
                rid!(request.goal_id),
                name,
                request
                    .picture_code
                    .as_ref()
                    .map(kit_contract::Code::as_str),
                target,
                floor,
                target_date.as_deref(),
                lock.as_deref(),
                request.lock_until_target,
            ))
            .await?;
        match found {
            Some((word,)) if word == "DONE" => {}
            Some((word,)) if word == "LOCK" => return Err(SavingsError::GoalLocked.into()),
            _ => return Err(Fault::Damaged),
        }
        let changed = load(tx, rid!(request.goal_id)).await?;
        let pot = self.facts(changed.pot()?).await?;
        self.shown_with(&changed, pot.booked)
    }

    /// An answer built without a call outside, for use inside a transaction.
    pub(crate) fn shown_with(&self, goal: &Goal, balance: Money) -> Result<SavingsGoal, Fault> {
        let optional = |d: &Option<String>| -> Result<_, Fault> {
            d.as_deref()
                .map(date)
                .transpose()?
                .map(calendar)
                .transpose()
        };
        let instant = |t: &Option<String>| {
            let parsed = t.as_deref().map(kit_ids::Instant::parse).transpose();
            parsed.map_err(|_| Fault::Damaged)
        };
        Ok(SavingsGoal {
            id: goal.id()?,
            owner_party_id: goal.owner()?,
            controller_party_id: goal.controller()?,
            pot_wallet_id: goal.pot()?,
            name_ref: id!(PrivateTextId, &goal.name_ref)?,
            picture_code: code(&goal.picture_code)?,
            target: goal.money(goal.target)?,
            target_date: optional(&goal.target_date)?,
            floor: goal.money(goal.floor)?,
            lock_until: optional(&goal.lock_until)?,
            lock_until_target: goal.lock_on_target,
            exit_requested_at: instant(&goal.exit_requested)?,
            exit_available_at: instant(&goal.exit_allowed)?,
            product_code: code(&goal.product_code)?,
            terms_version: goal.terms_version,
            state: state(&goal.state)?,
            balance,
            forecast_month: None,
            protection: self.protection(&goal.product_code)?,
            created_at: kit_ids::Instant::parse(&goal.created).map_err(|_| Fault::Damaged)?,
        })
    }

    /// Closes an empty goal: the pot first, which `wallets` refuses with money in it.
    pub(crate) async fn close_goal_flow(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: PartyId,
        goal: SavingsId,
    ) -> Result<SavingsGoal, Fault> {
        let found = self.mine(ctx, goal, party).await?;
        if found.state != "closed" {
            let pot = found.pot()?;
            if self.facts(pot).await?.booked.minor_units() != 0 {
                return Err(SavingsError::GoalNotEmpty.into());
            }
            self.boundaries.step_boundary(Boundary::new(
                "CloseGoal",
                "close_pot",
                Moment::BeforeSending,
            ));
            let closed = self.outside.close_pot(pot).await;
            if !closed.map_err(|_| Fault::Pending(goal))? {
                return Err(SavingsError::GoalNotEmpty.into());
            }
            self.boundaries.step_boundary(Boundary::new(
                "CloseGoal",
                "close_pot",
                Moment::BeforeStoring,
            ));
        }
        self.boundaries.step_boundary(Boundary::new(
            "CloseGoal",
            "close_goal",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.CloseGoal"), |tx| {
            Box::pin(async move {
                if once.first::<crate::CloseGoalResponse>(tx).await?.is_none() {
                    tx.run::<CloseRow>((rid!(goal),)).await?;
                    let row = load(tx, rid!(goal)).await?;
                    let shown = self.shown_with(&row, row.money(0)?)?;
                    once.keep(tx, &crate::CloseGoalResponse { goal: shown })
                        .await?;
                }
                let row = load(tx, rid!(goal)).await?;
                self.shown_with(&row, row.money(0)?)
            })
        })
        .await
    }
}

/// What `CreateGoal` writes.
#[derive(Clone)]
struct NewRow {
    request: CreateGoalRequest,
    floor: i64,
    version: u32,
    max: u32,
}

pub(crate) fn code(text: &str) -> Result<kit_contract::Code, Fault> {
    kit_contract::Code::parse(text).map_err(|_| Fault::Damaged)
}

fn state(text: &str) -> Result<SavingsGoalState, Fault> {
    match text {
        "open" => Ok(SavingsGoalState::Open),
        "reached" => Ok(SavingsGoalState::Reached),
        "closed" => Ok(SavingsGoalState::Closed),
        _ => Err(Fault::Damaged),
    }
}

/// The month in which the target is reached if saving goes on as in the window (`SAV-013`):
/// none without positive saving or once it is reached.
pub(crate) fn forecast(
    target: i64,
    balance: i64,
    net: i64,
    window_days: u32,
    today: Date,
) -> Option<Date> {
    let missing = i128::from(target).checked_sub(i128::from(balance))?;
    if missing <= 0 || net <= 0 {
        return None;
    }
    let product = missing.checked_mul(i128::from(window_days))?;
    let up = product.checked_add(i128::from(net).checked_sub(1)?)?;
    let days = i64::try_from(up.checked_div(i128::from(net))?).ok()?;
    let span = jiff::Span::new().try_days(days).ok()?;
    let reached = today.checked_add(span).ok()?;
    reached.first_of_month().checked_add(0.days()).ok()
}
