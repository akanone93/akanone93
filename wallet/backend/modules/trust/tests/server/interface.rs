// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The built operations pass the checks of their interface on a real database. One database
//! serves all samples and is put back by statements before each.

use core::future::{Future, ready};
use std::sync::Arc;

use kit_contract::suite::Bench;
use kit_contract::testing::{Ask, COMPANY, PERSON};
use kit_contract::{
    ActingFor, Admitted, Approval, Body, Call, Caller, Code, Declared, Door, EntityRef, Halted,
    Operation, Refusal, enter, leave,
};
use kit_db::Cause;
use kit_errors::GeneralError;
use serde_json::Value;
use trust::{CASES, OPERATIONS, TrustApi, TrustError, TrustStep, op};

use crate::calls::{Stop, nothing};
use crate::world::{OWNER, PHONE_2, World, hex, key, party, person};

const BUILT: [&str; 8] = [
    "GetSecurityOverview",
    "PutOffPoint",
    "SetEmergencyStop",
    "GetEmergencyStop",
    "KeepStop",
    "LiftEmergencyStop",
    "CreateStopCode",
    "EndStopCode",
];

/// The stop code stands in the first answer alone (`TRS-016`), so a repeat of
/// `CreateStopCode` cannot equal it. These two findings, and no others, follow from that.
const SHOWN_ONCE: [&str; 2] = [
    "trust.CreateStopCode: a repeat does not get the first answer",
    "trust.CreateStopCode: two at the same time do not get one answer",
];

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

fn built() -> &'static [Operation] {
    let built = OPERATIONS.iter().copied();
    let built: Vec<Operation> = built.filter(|o| BUILT.contains(&o.name)).collect();
    Box::leak(built.into_boxed_slice())
}

/// What the stage counts as done: stops, lifts, confirmations used, points put off, codes
/// ended and requests answered.
fn counted(world: &World) -> usize {
    let count = world.ask(
        "SELECT (SELECT coalesce(sum(stop_no + lift_no), 0) FROM trust.protection)
            + (SELECT count(*) FROM trust.used_approval)
            + (SELECT count(*) FROM trust.put_off)
            + (SELECT count(*) FROM trust.stop_code WHERE code_mac IS NULL)
            + (SELECT count(*) FROM trust.request WHERE answer IS NOT NULL)",
    );
    count.parse().unwrap()
}

struct Real {
    world: Arc<World>,
    before: usize,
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

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        built()
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        let call = &with_right(call);
        let world = &self.world;
        match operation {
            "GetSecurityOverview" => reads!(
                world,
                call,
                request,
                GetSecurityOverview,
                get_security_overview
            ),
            "PutOffPoint" => {
                let (admitted, request) = enter::<op::PutOffPoint>(call, request)?;
                let name = <op::PutOffPoint as Declared>::OPERATION.full_name;
                let api = &world.module;
                let mut context = world.context();
                let answer = context
                    .transaction_boxed(Cause::operation(name), |tx| {
                        let (admitted, request) = (&admitted, request.clone());
                        Box::pin(async move {
                            api.put_off_point(tx, admitted, request)
                                .await
                                .map_err(Stop::from)
                        })
                    })
                    .await
                    .map_err(|stop| Halted::from(stop.refusal().pass()))?;
                Ok(leave(&answer))
            }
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
            _ => Err(Halted::from(
                Refusal::<TrustError>::from(GeneralError::NotFound).pass(),
            )),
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

struct Stage {
    world: Arc<World>,
}

impl Bench for Stage {
    type Door = Real;

    async fn stage(&self, given: &str) -> Real {
        let world = Arc::clone(&self.world);
        world.reset();
        world.stub.restore();
        let owner = hex(&party(PERSON).to_bytes());
        world.force(
            "stop_code",
            &format!(
                "INSERT INTO trust.stop_code (party_id, code_mac, cause_id)
                 VALUES ('{owner}', sha256('code'), gen_random_uuid())"
            ),
        );
        world.stub.need("pin");
        prepare(&world, given).await;
        let before = counted(&world);
        Real { world, before }
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        ready(counted(&door.world).saturating_sub(door.before))
    }
}

fn sample_of_built(case: &Value) -> bool {
    let operation = case.get("operation").and_then(Value::as_str);
    operation.is_some_and(|o| BUILT.contains(&o))
}

// Verifies: ARC-070, ARC-036.
#[tokio::test(flavor = "multi_thread")]
async fn the_built_operations_pass_the_suite() {
    let mut cases: Value = serde_json::from_str(CASES).unwrap();
    cases.as_array_mut().unwrap().retain(sample_of_built);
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
    let stage = Stage {
        world: Arc::new(World::new().await),
    };
    let cases = cases.to_string();
    let found = Box::pin(kit_contract::suite::run::<_, TrustError>(
        &stage,
        built(),
        &cases,
        &elsewhere,
    ))
    .await;
    assert_eq!(found, SHOWN_ONCE);
}
