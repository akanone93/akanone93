// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every operation passes the checks of its interface on a real database. What a sample has
//! as fixed ID or time is staged by statements, for the situation and the operation.

use core::future::Future;
use std::sync::{Mutex, PoisonError};

use kit_contract::suite::Bench;
use kit_contract::testing::{Ask, COMPANY, PERSON};
use kit_contract::{
    ActingFor, Admitted, Approval, Body, Call, Caller, Code, Declared, Door, EntityRef, Halted,
    Language, Operation, Refusal, enter, leave,
};
use kit_db::Cause;
use kit_errors::GeneralError;
use serde_json::Value;
use trust::{CASES, OPERATIONS, TrustApi, TrustError, TrustStep, op};

use crate::calls::{Stop, nothing};
use crate::rows::{counted, known, put, rows_of};
use crate::world::{OWNER, PHONE_2, World, key, person};

/// The stop code stands in the first answer alone (`TRS-016`), so a repeat of
/// `CreateStopCode` cannot equal it. These two findings, and no others, follow from that.
const SHOWN_ONCE: [&str; 2] = [
    "trust.CreateStopCode: a repeat does not get the first answer",
    "trust.CreateStopCode: two at the same time do not get one answer",
];

/// Refusals that `movement` gives for this module: no operation here does, so their samples
/// are for the fake and for `movement`.
const GIVEN_BY_MOVEMENT: [&str; 3] = ["WLT-2411", "WLT-2412", "WLT-2420"];

/// What the request layer adds after it has checked the right of a company.
fn with_right(call: &Call) -> Call {
    let principal = call.principal();
    if principal.caller() != Caller::Business || principal.acting_for().is_none() {
        return call.clone();
    }
    let company = EntityRef::parse(COMPANY).unwrap();
    let right = ActingFor::proven(company, [Code::parse("manage").unwrap()]);
    let changed = Call::new(principal.clone().acting(right), call.deadline());
    match call.key() {
        Some(key) => changed.with_key(key.clone()),
        None => changed,
    }
}

pub(crate) struct Real {
    world: World,
    given: String,
    /// What was counted when the rows were in place; nothing before the first call.
    before: Mutex<Option<usize>>,
}

macro_rules! acts {
    ($world:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $world.context();
        let answer = $world
            .module
            .$method(&mut context, &admitted, request)
            .await;
        Ok(leave(&answer.map_err(|halt| Halted::from(halt.pass()))?))
    }};
}

macro_rules! reads {
    ($world:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $world.context();
        let answer = $world
            .module
            .$method(&mut context, &admitted, request)
            .await;
        Ok(leave(
            &answer.map_err(|refusal| Halted::from(refusal.pass()))?,
        ))
    }};
}

macro_rules! writes {
    ($world:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let name = <op::$op as Declared>::OPERATION.full_name;
        let api = &$world.module;
        let mut context = $world.context();
        let answer = context
            .transaction_boxed(Cause::operation(name), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(
                    async move { api.$method(tx, admitted, request).await.map_err(Stop::from) },
                )
            })
            .await
            .map_err(|stop| Halted::from(stop.refusal().pass()))?;
        Ok(leave(&answer))
    }};
}

impl Real {
    /// The rows that the samples of this operation name, once.
    fn ready(&self, call: &Call, operation: &str) {
        let mut before = self.before.lock().unwrap_or_else(PoisonError::into_inner);
        if before.is_some() {
            return;
        }
        let company = call.principal().caller() == Caller::Business;
        let owner = if company { COMPANY } else { PERSON };
        known(&self.world, owner, &self.given);
        put(&self.world, &rows_of(operation, &self.given, owner));
        *before = Some(counted(&self.world));
    }

    async fn call_more(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        let world = &self.world;
        match operation {
            "GetProtection" => reads!(world, call, request, GetProtection, get_protection),
            "SetProtection" => acts!(world, call, request, SetProtection, set_protection),
            "InviteTrustedPerson" => acts!(
                world,
                call,
                request,
                InviteTrustedPerson,
                invite_trusted_person
            ),
            "RemoveTrustedPerson" => acts!(
                world,
                call,
                request,
                RemoveTrustedPerson,
                remove_trusted_person
            ),
            "AnswerInvitation" => {
                acts!(world, call, request, AnswerInvitation, answer_invitation)
            }
            "Resign" => acts!(world, call, request, Resign, resign),
            "GetWarning" => reads!(world, call, request, GetWarning, get_warning),
            "AnswerWarning" => acts!(world, call, request, AnswerWarning, answer_warning),
            "ReportFraud" => acts!(world, call, request, ReportFraud, report_fraud),
            "AddToReport" => acts!(world, call, request, AddToReport, add_to_report),
            "WithdrawReport" => acts!(world, call, request, WithdrawReport, withdraw_report),
            "GetReport" => reads!(world, call, request, GetReport, get_report),
            "ListReports" => reads!(world, call, request, ListReports, list_reports),
            "GetReportNote" => reads!(world, call, request, GetReportNote, get_report_note),
            "ReportFor" => acts!(world, call, request, ReportFor, report_for),
            "PublishFraudNotice" => writes!(
                world,
                call,
                request,
                PublishFraudNotice,
                publish_fraud_notice
            ),
            "EndFraudNotice" => {
                writes!(world, call, request, EndFraudNotice, end_fraud_notice)
            }
            "GetWarningReport" => {
                reads!(world, call, request, GetWarningReport, get_warning_report)
            }
            _ => Err(Halted::from(
                Refusal::<TrustError>::from(GeneralError::NotFound).pass(),
            )),
        }
    }
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        let call = &with_right(call);
        self.ready(call, operation);
        let world = &self.world;
        match operation {
            "GetSecurityOverview" => reads!(
                world,
                call,
                request,
                GetSecurityOverview,
                get_security_overview
            ),
            "PutOffPoint" => writes!(world, call, request, PutOffPoint, put_off_point),
            "SetEmergencyStop" => {
                acts!(world, call, request, SetEmergencyStop, set_emergency_stop)
            }
            "GetEmergencyStop" => {
                reads!(world, call, request, GetEmergencyStop, get_emergency_stop)
            }
            "KeepStop" => acts!(world, call, request, KeepStop, keep_stop),
            "LiftEmergencyStop" => {
                acts!(world, call, request, LiftEmergencyStop, lift_emergency_stop)
            }
            "CreateStopCode" => acts!(world, call, request, CreateStopCode, create_stop_code),
            "EndStopCode" => acts!(world, call, request, EndStopCode, end_stop_code),
            _ => self.call_more(call, operation, request).await,
        }
    }
}

fn testing<O: Declared>(caller: Caller, shown: Approval) -> Admitted<O> {
    let call = Ask::new(O::OPERATION, caller).unwrap().showing(&[shown]);
    Admitted::check(&with_right(&call.call().unwrap())).unwrap()
}

async fn stopped(world: &World, caller: Caller) {
    let admitted = testing::<op::SetEmergencyStop>(caller, Approval::Session);
    let mut ctx = world.context();
    let done = world
        .module
        .set_emergency_stop(&mut ctx, &admitted, nothing());
    done.await.unwrap();
}

async fn prepare(world: &World, given: &str) {
    match given {
        "exits do not answer" => {
            world
                .stub
                .state()
                .silent
                .insert((None, TrustStep::Exits.code()));
        }
        "too many stops from one address" => {
            world
                .stub
                .state()
                .settings
                .as_mut()
                .unwrap()
                .stops_per_network = 0;
        }
        "a stop is active" => stopped(world, Caller::Customer).await,
        "a stop of the company is active" => stopped(world, Caller::Business).await,
        "another phone set the stop" => {
            let admitted = person(OWNER.on(PHONE_2), key()).unwrap();
            let mut ctx = world.context();
            let done = world
                .module
                .set_emergency_stop(&mut ctx, &admitted, nothing());
            done.await.unwrap();
        }
        "a lift is waiting" => {
            stopped(world, Caller::Customer).await;
            // Its own key and confirmation, so that the sample is a new intention.
            world.lift(OWNER.plus(9999)).await.unwrap();
        }
        "the phone is new" => {
            stopped(world, Caller::Customer).await;
            world.stub.state().standing.as_mut().unwrap().cooling_off = true;
        }
        _ => {}
    }
}

/// Every situation has a database of its own. They are made ahead beside the test, because one
/// after the other they take most of its time.
pub(crate) struct Stage {
    ready: tokio::sync::Mutex<tokio::sync::mpsc::Receiver<World>>,
    _makers: kit_jobs::Tasks,
}

impl Stage {
    pub(crate) fn new() -> Self {
        let mut makers = kit_jobs::Tasks::new();
        let (ahead, ready) = tokio::sync::mpsc::channel(3);
        for _ in 0..3 {
            let ahead = ahead.clone();
            makers.start(async move { while ahead.send(World::new().await).await.is_ok() {} });
        }
        Self {
            ready: tokio::sync::Mutex::new(ready),
            _makers: makers,
        }
    }

    pub(crate) async fn world(&self) -> World {
        self.ready.lock().await.recv().await.unwrap()
    }
}

impl Bench for Stage {
    type Door = Real;

    async fn stage(&self, given: &str) -> Real {
        let world = self.world().await;
        world.stub.need("pin");
        // The samples of a notice have English alone.
        world.stub.state().languages = Some(vec![Language::parse("en").unwrap()]);
        prepare(&world, given).await;
        Real {
            world,
            given: given.to_owned(),
            before: Mutex::new(None),
        }
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        let before = *door.before.lock().unwrap_or_else(PoisonError::into_inner);
        let now = before.map(|before| counted(&door.world).saturating_sub(before));
        core::future::ready(now.unwrap_or(0))
    }
}

// Verifies: ARC-070, ARC-036.
#[tokio::test(flavor = "multi_thread")]
async fn every_operation_passes_the_suite() {
    let mut cases: Value = serde_json::from_str(CASES).unwrap();
    cases.as_array_mut().unwrap().retain(|case| {
        let code = case.pointer("/refusal/code").and_then(Value::as_str);
        !code.is_some_and(|code| GIVEN_BY_MOVEMENT.contains(&code))
    });
    let shown: Vec<String> = cases
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c.pointer("/refusal/code").and_then(Value::as_str))
        .map(str::to_owned)
        .collect();
    let elsewhere: Vec<kit_errors::Code> =
        <TrustError as kit_contract::ContractError>::documented()
            .iter()
            .copied()
            .filter(|code| !shown.contains(&code.to_string()))
            .collect();
    let stage = Stage::new();
    let cases = cases.to_string();
    let found = Box::pin(kit_contract::suite::run::<_, TrustError>(
        &stage, OPERATIONS, &cases, &elsewhere,
    ))
    .await;
    assert_eq!(found, SHOWN_ONCE);
}
