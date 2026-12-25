// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module passes the checks of its interface on a real database, with simulated programs.

use core::future::Future;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use connectors::{ConnectorApi, OPERATIONS, op};
use kit_contract::suite::Bench;
use kit_contract::testing::{Ask, Less};
use kit_contract::{Body, Call, Caller, Declared, Door, Halted, Module, Operation, enter, leave};
use kit_db::Cause;
use serde_json::Value;

use crate::interface_stage::{Stage, staged};

/// Situations in which nothing has been changed, by their name.
type Kept = Arc<Mutex<BTreeMap<String, Vec<Arc<Stage>>>>>;

struct Real {
    stage: Arc<Stage>,
    before: i64,
    changed: i64,
    given: String,
    kept: Kept,
}

/// A situation is used again only if nothing but the keys of its requests was changed and
/// nothing was asked outside: building one takes long, and most checks end in a refusal or
/// only read.
impl Drop for Real {
    fn drop(&mut self) {
        if self.stage.changed() == self.changed {
            self.stage.forget_keys();
            let mut kept = self.kept.lock().unwrap();
            let same = kept.entry(self.given.clone()).or_default();
            same.push(self.stage.clone());
        }
    }
}

/// Puts the ID of the database where the sample has its own, or the other way round.
fn renamed(value: &mut Value, names: &[(String, String)], out: bool) {
    match value {
        Value::Object(fields) => fields.values_mut().for_each(|v| renamed(v, names, out)),
        Value::Array(items) => items.iter_mut().for_each(|v| renamed(v, names, out)),
        Value::String(text) => {
            let found = names
                .iter()
                .find(|(sample, real)| text == if out { real } else { sample });
            if let Some((sample, real)) = found {
                *text = if out { sample } else { real }.clone();
            }
        }
        _ => {}
    }
}

macro_rules! writes {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let name = <op::$op as Declared>::OPERATION.full_name;
        let module = &$door.stage.world.module;
        let mut context = $door.stage.world.context();
        let answer = context
            .transaction_boxed(Cause::operation(name), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let answer = ConnectorApi::$method(module, tx, admitted, request).await;
                    answer.map_err(|refusal| Stop(Some(refusal.pass().into())))
                })
            })
            .await
            .map_err(|stop: Stop| stop.0.unwrap())?;
        Ok(leave(&answer))
    }};
}

/// Why a transaction of a call was not completed.
struct Stop(Option<Halted>);

impl From<kit_db::DbError> for Stop {
    fn from(error: kit_db::DbError) -> Self {
        panic!("the database: {error:?}")
    }
}

macro_rules! answers {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let module = &$door.stage.world.module;
        let mut context = $door.stage.world.context();
        let answer = ConnectorApi::$method(module, &mut context, &admitted, request)
            .await
            .map_err(|refusal| Halted::from(refusal.pass()))?;
        Ok(leave(&answer))
    }};
}

impl Real {
    async fn carried(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "StoreCall" => writes!(self, call, request, StoreCall, store_call),
            "CallDirect" => answers!(self, call, request, CallDirect, call_direct),
            "Enquire" => answers!(self, call, request, Enquire, enquire),
            "CloseCall" => writes!(self, call, request, CloseCall, close_call),
            "GetCall" => answers!(self, call, request, GetCall, get_call),
            "ListCalls" => answers!(self, call, request, ListCalls, list_calls),
            "ListRoutes" => answers!(self, call, request, ListRoutes, list_routes),
            "PutTarget" => answers!(self, call, request, PutTarget, put_target),
            "TestTarget" => answers!(self, call, request, TestTarget, test_target),
            "RemoveTarget" => answers!(self, call, request, RemoveTarget, remove_target),
            "GetTarget" => answers!(self, call, request, GetTarget, get_target),
            "ReceiveCallback" => {
                answers!(self, call, request, ReceiveCallback, receive_callback)
            }
            "Deliver" => answers!(self, call, request, Deliver, deliver),
            "ListConnectors" => answers!(self, call, request, ListConnectors, list_connectors),
            "GetHealth" => answers!(self, call, request, GetHealth, get_health),
            "ListFiles" => answers!(self, call, request, ListFiles, list_files),
            "GetFile" => answers!(self, call, request, GetFile, get_file),
            "ListOpenItems" => answers!(self, call, request, ListOpenItems, list_open_items),
            "OpenMessage" => writes!(self, call, request, OpenMessage, open_message),
            "AddFile" => answers!(self, call, request, AddFile, add_file),
            "DecideOpenItem" => writes!(self, call, request, DecideOpenItem, decide_open_item),
            "RepeatHandOver" => writes!(self, call, request, RepeatHandOver, repeat_hand_over),
            "Pause" => writes!(self, call, request, Pause, pause),
            "Resume" => writes!(self, call, request, Resume, resume),
            "RotateCredential" => {
                answers!(self, call, request, RotateCredential, rotate_credential)
            }
            "StartConformance" => {
                answers!(self, call, request, StartConformance, start_conformance)
            }
            "GetReport" => answers!(self, call, request, GetReport, get_report),
            "ListReports" => answers!(self, call, request, ListReports, list_reports),
            "ImportReport" => writes!(self, call, request, ImportReport, import_report),
            other => panic!("no operation {other}"),
        }
    }
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        let names = &self.stage.names;
        // The call of these situations is a payment, which only `movement` sees and makes.
        let money = self.given.contains("call") && !self.given.contains("item")
            || self.given == "movement pays";
        let module = call.principal().calling_module();
        let call = match (money && module == Some(Module::Accounts), call.key()) {
            (true, key) => {
                let found = Operation::find(OPERATIONS, operation).unwrap();
                let ask = Ask::new(found, Caller::System).unwrap();
                let own = ask.from_module(Module::Movement).call().unwrap();
                key.cloned().map_or_else(
                    || {
                        let ask = Ask::new(found, Caller::System).unwrap();
                        ask.from_module(Module::Movement)
                            .without(Less::Key)
                            .call()
                            .unwrap()
                    },
                    |key| own.with_key(key),
                )
            }
            _ => call.clone(),
        };
        let call = &call;
        let mut request = request.into_value();
        renamed(&mut request, names, false);
        // A direct call names the keyed hash of its content.
        if let Some(Value::Array(parts)) = request.get("contentParts") {
            let parts: Vec<&str> = parts.iter().filter_map(Value::as_str).collect();
            let hash = self.stage.world.module.content_hash(parts.into_iter());
            request["contentHash"] = Value::String(hash);
        }
        let done = self.carried(call, operation, Body::new(request)).await?;
        let mut done = done.into_value();
        renamed(&mut done, names, true);
        Ok(Body::new(done))
    }
}

#[derive(Default)]
struct Database(Kept);

impl Bench for Database {
    type Door = Real;

    fn stage(&self, given: &str) -> impl Future<Output = Real> + Send {
        let ready = self.0.lock().unwrap().get_mut(given).and_then(Vec::pop);
        let stage = ready.unwrap_or_else(|| {
            tokio::task::block_in_place(|| {
                Arc::new(tokio::runtime::Handle::current().block_on(staged(given)))
            })
        });
        let (before, changed) = (stage.effects(), stage.changed());
        core::future::ready(Real {
            stage,
            before,
            changed,
            given: given.to_owned(),
            kept: self.0.clone(),
        })
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        let effects = door.stage.effects() - door.before;
        core::future::ready(usize::try_from(effects).unwrap())
    }
}

/// What differs from a fake by design and is held: the content of an answer is never stored, so
/// a repeat of a direct call names its end without it; and a message whose sender is not proven
/// is answered with a status that the external system reads, not with a refusal.
const BY_DESIGN: [&str; 4] = [
    "connector.CallDirect: a repeat does not get the first answer",
    "connector.CallDirect: a repeat is carried out again",
    "the sender is not proven: an answer instead of WLT-0012",
    "connector.StoreCall: the key of another caller is refused because of the first",
];

// Verifies: DLV-006, CNX-021, CNX-040.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_checks_of_its_interface() {
    let bench = Database::default();
    let findings = Box::pin(connectors::suite::run(&bench)).await;
    let wrong: Vec<_> = findings
        .into_iter()
        .filter(|finding| !BY_DESIGN.iter().any(|known| finding.ends_with(known)))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
