// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations as the request layer calls them, and the suite of the interface against the
//! real module.

use insights::{CASES, InsightApi, InsightError, OPERATIONS, op};
use kit_contract::testing::Ask;
use kit_contract::{Body, Call, Caller, Door, Halted, Operation, Refusal, UuidText, enter, leave};
use kit_db::{Cause, DbError};
use kit_errors::GeneralError;
use serde_json::Value;

use crate::world::World;

macro_rules! reads {
    ($world:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $world.context();
        let done = $world
            .module
            .$method(&mut context, &admitted, request)
            .await;
        Ok(leave(&done?))
    }};
}

enum Stop {
    Refused(Refusal<InsightError>),
    Database,
}

impl From<DbError> for Stop {
    fn from(_: DbError) -> Self {
        Self::Database
    }
}

/// The change stands in the transaction of the caller, which a refusal takes back.
macro_rules! writes {
    ($world:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let module = &$world.module;
        let mut context = $world.context();
        let outcome = context
            .transaction_boxed(
                Cause::operation(concat!("insight.", stringify!($op))),
                |tx| {
                    let (admitted, request) = (&admitted, request.clone());
                    Box::pin(async move {
                        let done = module.$method(tx, admitted, request).await;
                        done.map_err(Stop::Refused)
                    })
                },
            )
            .await;
        match outcome {
            Ok(answer) => Ok(leave(&answer)),
            Err(Stop::Refused(refusal)) => Err(refusal.into()),
            Err(Stop::Database) => {
                let error = GeneralError::StoppedForSafety;
                Err(Refusal::<InsightError>::from(error).into())
            }
        }
    }};
}

impl Door for World {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        match name {
            "GetOverview" => reads!(self, call, request, GetOverview, get_overview),
            "GetSpending" => reads!(self, call, request, GetSpending, get_spending),
            "Export" => reads!(self, call, request, Export, export),
            "ListBudgets" => reads!(self, call, request, ListBudgets, list_budgets),
            "ListRecurring" => reads!(self, call, request, ListRecurring, list_recurring),
            "GetForecast" => reads!(self, call, request, GetForecast, get_forecast),
            "GetYearSummary" => reads!(self, call, request, GetYearSummary, get_year_summary),
            "GetQuality" => reads!(self, call, request, GetQuality, get_quality),
            "GetCreditScore" => reads!(self, call, request, GetCreditScore, get_credit_score),
            "SetCategory" => writes!(self, call, request, SetCategory, set_category),
            "SetBudget" => writes!(self, call, request, SetBudget, set_budget),
            "DeleteBudget" => writes!(self, call, request, DeleteBudget, delete_budget),
            "SetRecurring" => writes!(self, call, request, SetRecurring, set_recurring),
            "Recalculate" => writes!(self, call, request, Recalculate, recalculate),
            _ => Err(Refusal::<InsightError>::from(GeneralError::NotFound).into()),
        }
    }
}

impl World {
    /// One call; the answer, or the code of the refusal.
    pub(crate) async fn call_as(
        &self,
        ask: &Ask,
        name: &str,
        key: u32,
        request: Value,
    ) -> Result<Value, String> {
        let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
        let call = ask.call().unwrap().with_key(key);
        match self.call(&call, name, Body::new(request)).await {
            Ok(body) => Ok(body.into_value()),
            Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
            Err(Halted::Unknown(unknown)) => Err(format!("unknown {}", unknown.code())),
        }
    }

    /// A call of the person.
    pub(crate) async fn ask(&self, name: &str, key: u32, request: Value) -> Result<Value, String> {
        self.call_as(&caller(name, Caller::Customer), name, key, request)
            .await
    }
}

pub(crate) fn caller(name: &str, kind: Caller) -> Ask {
    let operation = Operation::find(OPERATIONS, name).unwrap();
    Ask::new(operation, kind).unwrap()
}
