// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every operation passes the checks of its interface on a real database. One database is put
//! back by statements before each sample that reaches the module. What does not pass stands by
//! name in `suite.txt`; a new or a gone finding fails the test.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use kit_contract::suite::Bench;
use kit_contract::{
    Assurance, Body, Call, Declared, Device, Door, Halted, Operation, Refusal, Value, enter, leave,
};
use kit_db::Cause;
use kit_errors::GeneralError;
use kit_ids::Instant;
use onboarding::{OPERATIONS, OnboardingApi, OnboardingError, op};
use tokio::sync::OnceCell;

use crate::interface_rows::{Staged, counted, prepare};
use crate::interface_sql::DAY;
use crate::world::{Stop, World};

/// The time that stands in the samples.
const SAMPLE: &str = "2026-12-01T09:15:04.120Z";

pub(crate) struct Real {
    pub(crate) world: Arc<World>,
    given: String,
    /// The rows of the situation, once, when the first call reaches the module.
    staged: OnceCell<Staged>,
    effects: Mutex<usize>,
}

macro_rules! acts {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let raw = $request.clone().into_value();
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        $door.ready($call, stringify!($op), &raw).await;
        let mut context = $door.world.context();
        let answer = OnboardingApi::$method(&$door.world.module, &mut context, &admitted, request);
        Ok(leave(&answer.await.map_err(|h| Halted::from(h.pass()))?))
    }};
}

macro_rules! writes {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let raw = $request.clone().into_value();
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        $door.ready($call, stringify!($op), &raw).await;
        let name = <op::$op as Declared>::OPERATION.full_name;
        let module = &$door.world.module;
        let mut context = $door.world.context();
        let answer = context
            .transaction_boxed(Cause::operation(name), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let done = module.$method(tx, admitted, request).await;
                    // A refused change is rolled back, as the request layer does.
                    Ok::<_, Stop>(match done {
                        Ok(done) => done,
                        Err(refused) => return Err(Stop::Halted(Halted::from(refused.pass()))),
                    })
                })
            })
            .await;
        match answer {
            Ok(answer) => Ok(leave(&answer)),
            Err(Stop::Halted(halted)) => Err(halted),
            Err(other) => panic!("the database refused: {other:?}"),
        }
    }};
}

impl Real {
    async fn ready(&self, call: &Call, operation: &str, request: &Value) {
        let staging = || prepare(&self.world, &self.given, operation, call, request);
        self.staged.get_or_init(staging).await;
    }

    async fn carry(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "GetRequirements" => {
                acts!(self, call, request, GetRequirements, get_requirements)
            }
            "Start" => acts!(self, call, request, Start, start),
            "SubmitStep" => acts!(self, call, request, SubmitStep, submit_step),
            "GetApplication" => acts!(self, call, request, GetApplication, get_application),
            "Resume" => acts!(self, call, request, Resume, resume),
            "CancelApplication" => {
                writes!(self, call, request, CancelApplication, cancel_application)
            }
            "LinkCustomer" => acts!(self, call, request, LinkCustomer, link_customer),
            "StartUpgrade" => writes!(self, call, request, StartUpgrade, start_upgrade),
            "StartAssisted" => acts!(self, call, request, StartAssisted, start_assisted),
            "DecideApplication" => {
                writes!(self, call, request, DecideApplication, decide_application)
            }
            _ => self.carry_more(call, operation, request).await,
        }
    }

    async fn carry_more(
        &self,
        call: &Call,
        operation: &str,
        request: Body,
    ) -> Result<Body, Halted> {
        match operation {
            "ApproveDataReview" => {
                acts!(self, call, request, ApproveDataReview, approve_data_review)
            }
            "OpenImage" => writes!(self, call, request, OpenImage, open_image),
            "ListApplications" => {
                acts!(self, call, request, ListApplications, list_applications)
            }
            "ListClosures" => acts!(self, call, request, ListClosures, list_closures),
            "RequestClosure" => acts!(self, call, request, RequestClosure, request_closure),
            "GetClosure" => acts!(self, call, request, GetClosure, get_closure),
            "CancelClosure" => acts!(self, call, request, CancelClosure, cancel_closure),
            "PutJourney" => writes!(self, call, request, PutJourney, put_journey),
            "ListJourneys" => acts!(self, call, request, ListJourneys, list_journeys),
            "GetMeasures" => acts!(self, call, request, GetMeasures, get_measures),
            "GetStanding" => acts!(self, call, request, GetStanding, get_standing),
            _ => Err(Halted::from(
                Refusal::<OnboardingError>::from(GeneralError::NotFound).pass(),
            )),
        }
    }
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        let call = &with_device(call, &self.given);
        let answer = Box::pin(self.carry(call, operation, request)).await;
        if let Some(staged) = self.staged.get() {
            let now = counted(&self.world).saturating_sub(staged.before);
            let mut effects = self.effects.lock().unwrap_or_else(PoisonError::into_inner);
            *effects = now.max(*effects);
        }
        let mut answer = answer?.into_value();
        if let Some(staged) = self.staged.get() {
            settle(&mut answer, staged.at);
        }
        Ok(Body::new(answer))
    }
}

/// The call from a weaker phone, where the situation says so.
fn with_device(call: &Call, given: &str) -> Call {
    let principal = call.principal();
    let Some(device) = principal.device() else {
        return call.clone();
    };
    if given != "the device has assurance level 1" {
        return call.clone();
    }
    let weak = Device {
        id: device.id,
        assurance: Assurance::Al1,
    };
    let changed = Call::new(principal.clone().on_device(weak), call.deadline());
    match call.key() {
        Some(key) => changed.with_key(key.clone()),
        None => changed,
    }
}

/// The answer in the words of the samples: their times for the times of this run, their party,
/// and only the steps that were taken, because the samples list no open one (the module lists
/// every step of the journey, `journeys.rs`).
fn settle(value: &mut Value, at: i64) {
    match value {
        Value::String(text) => {
            if let Ok(found) = Instant::parse(text) {
                let sample = Instant::parse(SAMPLE).unwrap().unix_millis();
                let after = found.unix_millis() - at;
                for days in [0, 2, 14, 30] {
                    if (after - days * DAY).abs() < 600_000 {
                        let back = Instant::from_unix_millis(sample + days * DAY).unwrap();
                        *text = back.to_string();
                        return;
                    }
                }
            } else if text == kit_contract::testing::PERSON {
                "pty_01m8qedc00e008000000000001".clone_into(text);
            }
        }
        Value::Array(list) => list.iter_mut().for_each(|item| settle(item, at)),
        Value::Object(fields) => {
            if let Some(Value::Array(steps)) = fields.get_mut("steps") {
                steps.retain(|step| step["status"] != "ONBOARDING_STEP_STATUS_OPEN");
            }
            fields.values_mut().for_each(|item| settle(item, at));
        }
        _ => {}
    }
}

struct Stage(Arc<World>);

impl Bench for Stage {
    type Door = Real;

    fn stage(&self, given: &str) -> impl Future<Output = Real> + Send {
        core::future::ready(Real {
            world: Arc::clone(&self.0),
            given: given.to_owned(),
            staged: OnceCell::new(),
            effects: Mutex::new(0),
        })
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        core::future::ready(*door.effects.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

// Verifies: ARC-070, ARC-036, ARC-055.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_checks_of_its_interface() {
    let stage = Stage(Arc::new(World::new().await));
    let found = Box::pin(onboarding::suite::run(&stage)).await;
    let found: BTreeSet<String> = found.into_iter().collect();
    let listed: BTreeSet<String> = include_str!("suite.txt")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(str::to_owned)
        .collect();
    let new: Vec<_> = found.difference(&listed).collect();
    let gone: Vec<_> = listed.difference(&found).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "new: {new:#?}\ngone: {gone:#?}"
    );
}
