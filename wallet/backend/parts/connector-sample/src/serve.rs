// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the operations answer. The external system is `wallet-sim`.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::Write as _;

use aws_lc_rs::digest::{SHA256, digest};
use kit_ids::{Clock as _, SystemClock};
use kit_request::Home;
use serde_json::{Value, json};
use wallet_sim::{DEFAULT, Reply, Simulator};

const VERSION: &str = "1.0.0";
const SERVICE: &str = "/connector.v1.ConnectorService/";

/// What goes back over the connection.
pub(crate) enum Answer {
    Said(u16, Vec<u8>),
    Broken,
    Nothing,
}

pub(crate) struct State {
    home: Home,
    build: [u8; 32],
    simulator: Simulator,
    /// The configurations in memory, the latest last: version and digest.
    held: Vec<(String, [u8; 32])>,
    outbox: File,
    /// The keys whose message is in the outbox.
    written: BTreeSet<String>,
}

fn said(body: &Value) -> Answer {
    Answer::Said(200, body.to_string().into_bytes())
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn outcome(class: &str, detail: Option<&str>) -> Value {
    match detail {
        Some(detail) => json!({"class": class, "detail": detail}),
        None => json!({"class": class}),
    }
}

/// The alphabet of Base64 with padding.
fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0_u8; 4];
        for (to, from) in word.iter_mut().skip(1).zip(chunk) {
            *to = *from;
        }
        let number = u32::from_be_bytes(word);
        for (place, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let sign = usize::try_from((number >> shift) & 63).unwrap_or(0);
            let sign = SIGNS.get(sign).filter(|_| place <= chunk.len());
            out.push(sign.map_or('=', |s| char::from(*s)));
        }
    }
    out
}

impl State {
    pub(crate) fn new(home: Home, build: [u8; 32], now_ms: u64, outbox: File) -> Self {
        Self {
            home,
            build,
            simulator: Simulator::new(now_ms),
            held: Vec::new(),
            outbox,
            written: BTreeSet::new(),
        }
    }

    /// One request by its path.
    pub(crate) fn take(&mut self, path: &str, body: &[u8]) -> Answer {
        let Ok(request) = serde_json::from_slice::<Value>(body) else {
            return Answer::Said(400, Vec::new());
        };
        let context = request.get("context").cloned().unwrap_or_default();
        let ours = text(&context, "cell") == self.home.cell.to_string()
            && text(&context, "env") == "ENV_TEST";
        if !ours {
            return said(&json!({
                "outcome": outcome("ANSWER_CLASS_NOT_SENT", Some("DETAIL_WRONG_CONNECTOR")),
                "request_key": text(&context, "requestKey"),
            }));
        }
        let (kind, operation) = match path {
            "/connector.v1.SimStatusService/GetSimStatus" => ("sim_status", "GetSimStatus"),
            "/connector.v1.MessageDeliveryService/Send" => ("message_delivery", "Send"),
            _ => {
                return match path.strip_prefix(SERVICE) {
                    Some(name) => self.common(name, &request),
                    None => Answer::Said(404, Vec::new()),
                };
            }
        };
        self.operation(kind, operation, &context, &request)
    }

    fn common(&mut self, name: &str, request: &Value) -> Answer {
        let done = outcome("ANSWER_CLASS_DONE", None);
        match name {
            "Describe" => said(&json!({"outcome": done, "manifest": {
                "name": "connector-sample-simulator", "version": VERSION,
                "buildId": base64(&self.build), "contractVersion": "1.0", "simulator": true,
                "types": [
                    {"type": "sim_status", "operations": [{"name": "GetSimStatus"}]},
                    {"type": "message_delivery", "operations": [{"name": "Send"}]},
                ],
            }})),
            "Configure" => {
                let version = text(request, "configVersion");
                let document = text(request, "document");
                if version.is_empty() || document.is_empty() {
                    return said(&json!({"outcome": done, "state": "CONFIGURE_STATE_INVALID"}));
                }
                let mut sum = [0; 32];
                sum.copy_from_slice(digest(&SHA256, document.as_bytes()).as_ref());
                self.held.retain(|held| held.0 != version);
                self.held.push((version.to_owned(), sum));
                if self.held.len() > 2 {
                    self.held.remove(0);
                }
                said(&json!({"outcome": done, "state": "CONFIGURE_STATE_READY"}))
            }
            "CheckHealth" => self.health(&done),
            _ => Answer::Said(404, Vec::new()),
        }
    }

    fn health(&self, done: &Value) -> Answer {
        let Some((version, sum)) = self.held.last() else {
            return said(&json!({"outcome": done, "state": "HEALTH_ANSWER_DOWN"}));
        };
        let now = SystemClock.now().to_string();
        said(&json!({
            "outcome": done, "state": "HEALTH_ANSWER_OK", "version": VERSION,
            "buildId": base64(&self.build), "configVersion": version, "programTime": now,
            "gate": {
                "registrationDigest": base64(sum), "version": VERSION,
                // The simulator holds no credential; it names one, without a value, as
                // tested, so that its connector can be released in `test`.
                "credentials": [{"name": "simulated", "format": "none", "fingerprint": "none",
                    "state": "GATE_CREDENTIAL_STATE_CURRENT", "testedAt": now}],
            },
        }))
    }

    fn operation(&mut self, kind: &str, op: &str, context: &Value, request: &Value) -> Answer {
        let key = text(context, "requestKey");
        let refuse =
            |class, detail| said(&json!({"outcome": outcome(class, detail), "request_key": key}));
        let version = text(context, "configVersion");
        if !self.held.iter().any(|held| held.0 == version) {
            return refuse("ANSWER_CLASS_NOT_SENT", Some("DETAIL_CONFIG_UNKNOWN"));
        }
        let to = if op == "Send" { "to" } else { "phone" };
        let to = text(request, to);
        if key.is_empty() || to.is_empty() {
            return refuse("ANSWER_CLASS_NOT_SENT", Some("DETAIL_REQUEST_INVALID"));
        }
        let asked = json!({"op": op, "type": kind, "ref": key, "to": to}).to_string();
        match self
            .simulator
            .receive(DEFAULT, "connector", asked.as_bytes())
        {
            Ok(Reply::Answer {
                status: 200, body, ..
            }) => self.answered(op, key, request, &body),
            Ok(Reply::Answer { status: 429, .. }) => {
                refuse("ANSWER_CLASS_BUSY", Some("DETAIL_EXTERNAL_BUSY"))
            }
            Ok(Reply::Answer { status: 401, .. }) => refuse(
                "ANSWER_CLASS_NOT_SENT",
                Some("DETAIL_AUTHENTICATION_FAILED"),
            ),
            Ok(Reply::ConnectionRefused) => {
                refuse("ANSWER_CLASS_NOT_SENT", Some("DETAIL_CONNECT_FAILED"))
            }
            Ok(Reply::Nothing) => Answer::Nothing,
            Ok(Reply::Broken) => Answer::Broken,
            _ => refuse("ANSWER_CLASS_UNKNOWN", Some("DETAIL_SERVER_ERROR")),
        }
    }

    fn answered(&mut self, op: &str, key: &str, request: &Value, body: &[u8]) -> Answer {
        let Ok(found) = serde_json::from_slice::<Value>(body) else {
            return said(&json!({
                "outcome": outcome("ANSWER_CLASS_UNKNOWN", Some("DETAIL_ANSWER_UNREADABLE")),
                "request_key": key,
            }));
        };
        let class = match text(&found, "status") {
            "OK" => "ANSWER_CLASS_DONE",
            "ACCEPTED" => "ANSWER_CLASS_ACCEPTED",
            "NO" => "ANSWER_CLASS_REFUSED",
            "BUSY" => "ANSWER_CLASS_BUSY",
            _ => "ANSWER_CLASS_UNKNOWN",
        };
        // The answer names the request that the external system answered.
        let of = found.get("ref").and_then(Value::as_str).unwrap_or(key);
        let detail = (class == "ANSWER_CLASS_BUSY").then_some("DETAIL_EXTERNAL_BUSY");
        let mut envelope = outcome(class, detail);
        // What is done has the reference of the external system, what is refused its code.
        let known = [("id", "externalRef"), ("code", "externalCode")];
        if let Some(members) = envelope.as_object_mut() {
            for (from, to) in known {
                if let Some(value) = found.get(from).filter(|value| value.is_string()) {
                    members.insert(to.to_owned(), value.clone());
                }
            }
        }
        let mut answer = json!({"outcome": envelope, "request_key": of});
        if op == "Send" && class == "ANSWER_CLASS_DONE" && !self.written.contains(key) {
            let line = json!({"message_id": text(request, "message_id"),
                "to": text(request, "to"), "text": text(request, "text")});
            if writeln!(self.outbox, "{line}").is_err() {
                return Answer::Broken;
            }
            self.written.insert(key.to_owned());
        }
        if let Some(members) = answer.as_object_mut() {
            for name in ["state", "changed_within"] {
                if let Some(value) = found.get(name) {
                    members.insert(name.to_owned(), value.clone());
                }
            }
        }
        said(&answer)
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a failed step stops the test; the test knows the shape of its data"
)]
mod tests {
    use kit_request::Part;

    use super::*;

    const CELL: &str = "cel_01m8qedc00e008000000000001";

    fn started(folder: &std::path::Path) -> State {
        let home = Home {
            cell: CELL.parse().unwrap(),
            env: proofs::Env::Test,
            part: Part::Shared("connector-sample"),
        };
        let outbox = File::create(folder.join("outbox")).unwrap();
        let mut state = State::new(home, [1; 32], 0, outbox);
        let configure = json!({"context": context("k"), "configVersion": "c1", "document": "{}"});
        state.take(
            &format!("{SERVICE}Configure"),
            configure.to_string().as_bytes(),
        );
        state
    }

    fn context(key: &str) -> Value {
        json!({"cell": CELL, "env": "ENV_TEST", "configVersion": "c1", "requestKey": key})
    }

    fn told(state: &mut State, path: &str, body: &Value) -> Option<Value> {
        match state.take(path, body.to_string().as_bytes()) {
            Answer::Said(200, bytes) => serde_json::from_slice(&bytes).ok(),
            _ => None,
        }
    }

    // Verifies: CNX-003.
    #[test]
    fn a_message_is_written_into_the_outbox_once_and_nowhere_else() {
        let folder = std::env::temp_dir().join(format!("connector-sample-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut state = started(&folder);
        let send = "/connector.v1.MessageDeliveryService/Send";
        let body = json!({"context": context("a"), "message_id": "msg_1", "to": "+15550100200",
            "text": "123456"});
        for _ in 0..2 {
            let answer = told(&mut state, send, &body).unwrap();
            assert_eq!(answer["outcome"]["class"], "ANSWER_CLASS_DONE");
        }
        let written = std::fs::read_to_string(folder.join("outbox")).unwrap();
        assert_eq!(written.lines().count(), 1);
        // A live request and another cell are not taken.
        let mut live = body.clone();
        live["context"]["env"] = json!("ENV_LIVE");
        live["context"]["requestKey"] = json!("b");
        let answer = told(&mut state, send, &live).unwrap();
        assert_eq!(answer["outcome"]["detail"], "DETAIL_WRONG_CONNECTOR");
        let written = std::fs::read_to_string(folder.join("outbox")).unwrap();
        assert_eq!(written.lines().count(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn base64_is_padded() {
        assert_eq!(base64(b"a"), "YQ==");
        assert_eq!(base64(b"abc"), "YWJj");
    }
}
