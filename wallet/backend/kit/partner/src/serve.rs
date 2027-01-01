// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The requests of the part `connector` and their answers, as JSON of `connector.v1`. An
//! operation is carried out in a thread of its own, so that one external system that is slow
//! delays no other request and no health check.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use kit_connector::{ANSWER_BYTES, Detail, Earlier, Envelope, Program, hex, strict};
use kit_ids::{Clock as _, Instant, SystemClock};
use kit_wire::base64;
use proofs::Env;
use serde_json::{Map, Value, json};
use tokio::runtime::Handle;

use crate::Partner;
use crate::gate::{Line, ToGate};
use crate::run::{Run, refused};
use crate::server::{Answer, Take};

const COMMON: &str = "/connector.v1.ConnectorService/";
/// The longest wait for what the gate says about itself.
const GATE: Duration = Duration::from_secs(1);

pub(crate) struct State<P> {
    pub(crate) program: Program,
    pub(crate) connector_id: String,
    pub(crate) build: [u8; 32],
    pub(crate) gate: ToGate,
    pub(crate) partner: std::marker::PhantomData<fn() -> P>,
}

fn text<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name)?.as_str()
}

fn number(value: &Value, name: &str) -> Option<i64> {
    let value = value.get(name)?;
    value.as_i64().or_else(|| value.as_str()?.parse().ok())
}

fn millis(value: &Value, name: &str) -> Option<u64> {
    let at = Instant::parse(text(value, name)?).ok()?;
    u64::try_from(at.unix_millis()).ok()
}

fn now_ms() -> u64 {
    u64::try_from(SystemClock.now().unix_millis()).unwrap_or(0)
}

/// The name of the service of a type of the contract, such as `MessageDeliveryService`.
fn service(kind: &str) -> String {
    let word = |word: &str| {
        let mut letters = word.chars();
        let first = letters.next().map(|c| c.to_ascii_uppercase());
        first.into_iter().chain(letters).collect::<String>()
    };
    let name: String = kind.split('_').map(word).collect();
    format!("/connector.v1.{name}Service/")
}

fn envelope(context: &Value) -> Option<Envelope> {
    Some(Envelope {
        cell: text(context, "cell")?.to_owned(),
        env: match text(context, "env")? {
            "ENV_TEST" => Env::Test,
            "ENV_LIVE" => Env::Live,
            _ => return None,
        },
        connector_id: text(context, "connectorId")?.to_owned(),
        config_version: text(context, "configVersion")?.to_owned(),
        request_key: text(context, "requestKey")?.to_owned(),
        request_number: number(context, "requestNumber")?,
        deadline_ms: millis(context, "deadline")?,
    })
}

fn earlier(enquiry: &Value) -> Option<Earlier> {
    Some(Earlier {
        first_sent_ms: millis(enquiry, "firstSentAt")?,
        last_sent_ms: millis(enquiry, "lastSentAt")?,
        not_after_ms: match enquiry.get("notAfter") {
            Some(_) => Some(millis(enquiry, "notAfter")?),
            None => None,
        },
        // What is not said is taken for the worse: then nothing proves "never received".
        was_accepted: enquiry.get("wasAccepted").and_then(Value::as_bool) != Some(false),
    })
}

/// What is carried out, and with what.
struct Asked<'a> {
    operation: &'a str,
    fields: Option<&'a Map<String, Value>>,
    earlier: Option<Earlier>,
}

impl<P: Partner> State<P> {
    fn run(&self, runtime: &Handle, context: &Value, asked: &Asked<'_>) -> Value {
        let key = text(context, "requestKey").unwrap_or_default();
        let invalid = || refused(Detail::RequestInvalid, key);
        let Some(envelope) = envelope(context).filter(|e| !e.request_key.is_empty()) else {
            return invalid();
        };
        let words = (text(context, "instruction"), text(context, "permit"));
        let statements = match words {
            (Some(instruction), Some(permit)) => Some((instruction, permit)),
            (None, None) => None,
            _ => return refused(Detail::PermitInvalid, key),
        };
        let gate = Line {
            gate: &self.gate,
            runtime: runtime.clone(),
            number: envelope.request_number,
            attempt: number(context, "attempt").map_or(1, |n| u64::try_from(n).unwrap_or(1)),
            purpose: text(context, "purpose"),
        };
        let run = Run {
            program: &self.program,
            envelope: &envelope,
            fields: asked.fields,
            statements,
            earlier: asked.earlier,
            now_ms: now_ms(),
            gate,
        };
        P::run(asked.operation, run).unwrap_or_else(invalid)
    }

    fn describe(&self) -> Value {
        let manifest = self.program.describe();
        let names = manifest.operations.iter().map(|o| json!({"name": o.name}));
        let operations: Vec<Value> = names.collect();
        let types = manifest.types.iter();
        let types = types.map(|kind| json!({"type": kind, "operations": operations}));
        json!({
            "name": manifest.name, "version": manifest.version,
            "buildId": base64::write(&self.build), "contractVersion": manifest.contract_version,
            "simulator": manifest.simulator, "types": types.collect::<Vec<_>>(),
        })
    }

    /// Takes the signed document of this connector for exactly this build. The former one
    /// stays in use where it does not fit.
    fn configure(&self, request: &Value) -> Option<Vec<Value>> {
        let version = text(request, "configVersion").filter(|v| !v.is_empty())?;
        let document = strict(text(request, "document")?.as_bytes(), ANSWER_BYTES)?;
        let named = |name: &str| document.get(name).and_then(Value::as_str);
        let wrong = |path: &str| Some(vec![json!({"path": path, "code": "differs"})]);
        if named("connector_id") != Some(&self.connector_id) {
            return wrong("connector_id");
        }
        if named("build_id") != Some(&hex(&self.build)) {
            return wrong("build_id");
        }
        let none = Map::new();
        let settings = match document.get("settings") {
            Some(settings) => settings.as_object()?,
            None => &none,
        };
        let found = self.program.configure(version, settings);
        let found = found.iter();
        let found = found.map(|f| json!({"path": f.path, "code": f.code}));
        Some(found.collect())
    }

    async fn health(&self) -> Value {
        let said = self.gate.ask("GetState", &json!({}), GATE).await;
        let gate = said.ok().and_then(|answer| answer.get("state").cloned());
        let count = |name: &str| gate.as_ref().and_then(|g| number(g, name)).unwrap_or(0);
        let stopped = gate
            .as_ref()
            .and_then(|g| g.get("stopOrders")?.as_array())
            .is_some_and(|orders| !orders.is_empty());
        let (open, expected) = (count("connectionsOpen"), count("connectionsExpected"));
        let version = self.program.configured();
        let state = if gate.is_none() || version.is_none() || stopped || open == 0 && expected > 0 {
            "HEALTH_ANSWER_DOWN"
        } else if open < expected {
            "HEALTH_ANSWER_LIMITED"
        } else {
            "HEALTH_ANSWER_OK"
        };
        let mut answer = json!({
            "outcome": {"class": "ANSWER_CLASS_DONE"}, "state": state,
            "version": self.program.describe().version, "buildId": base64::write(&self.build),
            "configVersion": version.unwrap_or_default(),
            "programTime": SystemClock.now().to_string(),
        });
        if let (Some(answer), Some(gate)) = (answer.as_object_mut(), gate) {
            answer.insert("gate".to_owned(), gate);
        }
        answer
    }

    async fn common(&self, name: &str, request: &Value) -> Option<Value> {
        let done = json!({"class": "ANSWER_CLASS_DONE"});
        Some(match name {
            "Describe" => json!({"outcome": done, "manifest": self.describe()}),
            "CheckHealth" => self.health().await,
            "Configure" => {
                let found = self.configure(request);
                let ready = found.as_ref().is_some_and(Vec::is_empty);
                let state = if ready { "READY" } else { "INVALID" };
                json!({"outcome": done, "state": format!("CONFIGURE_STATE_{state}"),
                    "findings": found.unwrap_or_default()})
            }
            _ => return None,
        })
    }
}

async fn answered<P: Partner>(
    state: Arc<State<P>>,
    path: String,
    body: Bytes,
) -> Option<(u16, Vec<u8>)> {
    let Some(mut request) = strict(&body, ANSWER_BYTES) else {
        return Some((400, Vec::new()));
    };
    let context = request.remove("context").unwrap_or_default();
    let common = path.strip_prefix(COMMON).map(str::to_owned);
    let answer = match common.as_deref() {
        Some("GetOutcome") => {
            let enquired = request
                .get("enquiredOperation")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let earlier = request.get("enquiry").and_then(earlier);
            let (Some(operation), Some(earlier)) = (enquired, earlier) else {
                return Some((400, Vec::new()));
            };
            let runtime = Handle::current();
            let done = tokio::task::spawn_blocking(move || {
                let asked = Asked {
                    operation: &operation,
                    fields: None,
                    earlier: Some(earlier),
                };
                state.run(&runtime, &context, &asked)
            });
            // A thread that ended with a fault has said nothing, and the caller counts that so.
            done.await.ok()?
        }
        Some(name) => match state.common(name, &Value::Object(request)).await {
            Some(answer) => answer,
            None => return Some((404, Vec::new())),
        },
        None => {
            let kinds = state.program.describe().types.iter();
            let found = kinds.map(|kind| service(kind));
            let mut found = found.filter_map(|s| path.strip_prefix(&s).map(str::to_owned));
            let Some(operation) = found.next() else {
                return Some((404, Vec::new()));
            };
            let runtime = Handle::current();
            let done = tokio::task::spawn_blocking(move || {
                let asked = Asked {
                    operation: &operation,
                    fields: Some(&request),
                    earlier: None,
                };
                state.run(&runtime, &context, &asked)
            });
            done.await.ok()?
        }
    };
    Some((200, answer.to_string().into_bytes()))
}

impl<P: Partner> Take for State<P> {
    fn take(self: Arc<Self>, path: String, body: Bytes) -> Answer {
        Box::pin(answered(self, path, body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_service_has_the_name_of_its_type() {
        let name = service("message_delivery");
        assert_eq!(name, "/connector.v1.MessageDeliveryService/");
    }

    // Verifies: CNX-024.
    #[test]
    fn an_enquiry_that_does_not_say_it_counts_as_accepted_before() {
        let at = "2026-12-01T10:00:00.000Z";
        let mut said = json!({"firstSentAt": at, "lastSentAt": at});
        assert_eq!(earlier(&said).map(|e| e.was_accepted), Some(true));
        if let Some(fields) = said.as_object_mut() {
            fields.insert("wasAccepted".to_owned(), false.into());
        }
        assert_eq!(earlier(&said).map(|e| e.was_accepted), Some(false));
        assert!(earlier(&json!({"firstSentAt": at})).is_none());
    }
}
