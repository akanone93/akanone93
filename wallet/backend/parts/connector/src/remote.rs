// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One connector program reached over the sealed channel of the kit: a client of
//! `connector.v1`. Whatever is not a complete answer to exactly this request is no answer.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use connectors::{
    ConnectorAnswerClass, ConnectorCredentialAction, ConnectorCredentialState, ConnectorDetail,
    ConnectorInboundAnswer, CredentialReport, Description, Exchange, FileRead, GateAnswer,
    HealthAnswer, HealthWord, HttpAnswer, Inquiry, Later, ListedFile, Masking, Message, NewTarget,
    Program, Raw, Reading, Reply,
};
use kit_contract::{PersonalText, Value};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{Clock as _, Instant, SystemClock};
use kit_program::client::{self, Request, Target};
use kit_program::tls::{CertificateSource, Time};
use kit_request::{Home, Part};
use serde_json::{Map, Value as Json, json};

use crate::bytes::unbase64;

/// The name of the simulator in the cell. It says what it is.
pub(crate) const SAMPLE: Part = Part::Shared("connector-sample");
/// The name under which the simulator stands for its gate.
const SAMPLE_GATE: Part = Part::Shared("connector-sample-gate");
const CONNECTOR_SERVICE: &str = "connector.v1.ConnectorService";

/// The names of the program and of the gate of a connector, if these are their identities: the
/// simulator, or the two that carry the ID of the connector.
pub(crate) fn pair(home: Home, connector: &str, program: &str, gate: &str) -> Option<(Part, Part)> {
    let same = |(a, b): (Part, Part)| home.identity(a) == program && home.identity(b) == gate;
    if same((SAMPLE, SAMPLE_GATE)) {
        return Some((SAMPLE, SAMPLE_GATE));
    }
    // A name that is made at the start, once for each connector, lives as long as the program.
    let named = |before: &str| {
        let name = format!("{before}-{connector}").into_boxed_str();
        Part::Shared(Box::leak(name))
    };
    (connector != "sample" && program.ends_with(connector))
        .then(|| (named("connector"), named("gate")))
        .filter(|both| same(*both))
}
/// The longest time of a question about the program itself.
const ASKING: Duration = Duration::from_secs(2);

/// The connector program at one address.
#[derive(Clone)]
pub(crate) struct Remote {
    pub(crate) source: Arc<dyn CertificateSource>,
    pub(crate) home: Home,
    pub(crate) address: SocketAddr,
    /// The program and its gate.
    pub(crate) part: Part,
    pub(crate) gate: Part,
    pub(crate) connector: String,
    /// The release whose configuration the program holds.
    pub(crate) version: String,
    pub(crate) boundaries: Boundaries,
}

/// The service of an operation that this transport carries.
fn service(operation: &str) -> Option<&'static str> {
    match operation {
        "GetSimStatus" => Some("connector.v1.SimStatusService"),
        "GetStatus" | "Send" => Some("connector.v1.MessageDeliveryService"),
        "GetListEntry" | "ScreenParty" | "ScreenPayment" => Some("connector.v1.ScreeningService"),
        _ => None,
    }
}

fn text<'a>(value: &'a Json, name: &str) -> Option<&'a str> {
    value.get(name).and_then(Json::as_str)
}

fn digest_of(value: &Json, name: &str) -> Option<[u8; 32]> {
    <[u8; 32]>::try_from(unbase64(text(value, name)?)?).ok()
}

fn accepted<T: kit_contract::Wire>(text: String) -> Option<T> {
    T::accept(Value::String(text)).ok()
}

fn hex_of(bytes: &[u8]) -> String {
    let digit = |four: u8| char::from_digit(u32::from(four), 16);
    let both = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    both.filter_map(digit).collect()
}

/// What the program recorded about the messages; nothing where it is not whole.
fn record(messages: &Json) -> Option<Masking> {
    let one = |message: &Json| {
        Some(Message {
            sent: match text(message, "direction")? {
                "MESSAGE_DIRECTION_SENT" => true,
                "MESSAGE_DIRECTION_RECEIVED" => false,
                _ => return None,
            },
            at: text(message, "at")?.to_owned(),
            sha256: hex_of(&digest_of(message, "sha256")?),
            body_parts: vec![text(message, "maskedBody").unwrap_or_default().to_owned()],
        })
    };
    let masked = messages.as_array()?.iter().map(one);
    let masked: Vec<Message> = masked.collect::<Option<_>>()?;
    let hash = |sent: bool| {
        let found = masked.iter().find(|m| m.sent == sent);
        found.map_or_else(String::new, |m| m.sha256.clone())
    };
    Some(Masking {
        request_hash: hash(true),
        answer_hash: hash(false),
        masked,
    })
}

/// What the envelope of an answer says.
fn reply(outcome: &Json, content: Vec<PersonalText>) -> Option<Reply> {
    let class = text(outcome, "class")?;
    let class: ConnectorAnswerClass = accepted(format!("CONNECTOR_{class}"))?;
    let detail = match text(outcome, "detail") {
        Some(detail) => Some(accepted::<ConnectorDetail>(format!("CONNECTOR_{detail}"))?),
        None => None,
    };
    Some(Reply {
        class,
        detail,
        repeat_useful: outcome.get("repeatUseful") == Some(&Json::Bool(true)),
        retry_after: match text(outcome, "retryAfter") {
            Some(at) => Some(accepted::<Instant>(at.to_owned())?),
            None => None,
        },
        expected_by: None,
        external_ref: text(outcome, "externalRef").map(str::to_owned),
        external_code: text(outcome, "externalCode").map(str::to_owned),
        statement: text(outcome, "statement").map(str::to_owned),
        content,
        record: outcome.get("messages").and_then(record).map(Box::new),
    })
}

/// The reply to the request with this key; an answer that names another request is none.
fn answered(answer: &Json, key: &str) -> Option<Reply> {
    if text(answer, "request_key") != Some(key) {
        return None;
    }
    let mut fields: Map<String, Json> = answer.as_object()?.clone();
    fields.remove("outcome");
    fields.remove("request_key");
    let content = vec![PersonalText::new(Json::Object(fields).to_string())];
    reply(answer.get("outcome")?, content)
}

/// The request of an operation of a type: the envelope and the fields of the content.
fn request_of(envelope: Json, content: &str) -> Option<Json> {
    let mut fields: Map<String, Json> = serde_json::from_str(content).ok()?;
    if fields.insert("context".to_owned(), envelope).is_some() {
        return None;
    }
    Some(Json::Object(fields))
}

fn credential(value: &Json) -> Option<CredentialReport> {
    let state = match text(value, "state")? {
        "GATE_CREDENTIAL_STATE_PREPARED" => ConnectorCredentialState::Prepared,
        "GATE_CREDENTIAL_STATE_CURRENT" => ConnectorCredentialState::Current,
        "GATE_CREDENTIAL_STATE_PREVIOUS" => ConnectorCredentialState::Previous,
        _ => return None,
    };
    let instant = |name: &str| match text(value, name) {
        Some(at) => accepted::<Instant>(at.to_owned()).map(Some),
        None => Some(None),
    };
    Some(CredentialReport {
        name: text(value, "name")?.to_owned(),
        format: text(value, "format")?.to_owned(),
        fingerprint: text(value, "fingerprint")?.to_owned(),
        state,
        valid_from: None,
        expires_at: instant("expiresAt")?,
        tested_at: instant("testedAt")?,
        change_id: None,
        second_possible: false,
    })
}

impl Remote {
    /// The identity that the handshake demands of the program.
    pub(crate) fn expected(&self) -> String {
        self.home.identity(self.part)
    }

    pub(crate) fn is_sample(&self) -> bool {
        self.part == SAMPLE
    }

    async fn call(
        &self,
        service: &'static str,
        operation: &str,
        body: &Json,
        time: Duration,
    ) -> Option<Json> {
        let target = Target {
            part: self.part,
            address: self.address,
            service,
            boundaries: self.boundaries.clone(),
        };
        let body = body.to_string();
        let request = Request {
            operation,
            module: None,
            purpose: "",
            body: body.as_bytes(),
            time,
            headers: &[],
        };
        self.boundaries.step_boundary(Boundary::new(
            "connector.Program",
            "call",
            Moment::BeforeSending,
        ));
        let clock: Time = Arc::new(SystemClock);
        let answer = client::call(self.source.clone(), self.home, &target, request, clock);
        let answer = answer.await.ok().filter(|answer| answer.status == 200)?;
        serde_json::from_slice(&answer.body).ok()
    }

    /// The envelope of a request.
    fn context(&self, key: &str, number: i64, attempt: i32, deadline: Instant) -> Json {
        let env = match self.home.env {
            proofs::Env::Test => "ENV_TEST",
            proofs::Env::Live => "ENV_LIVE",
        };
        json!({
            "cell": self.home.cell.to_string(), "env": env,
            "connectorId": self.connector, "configVersion": self.version,
            "requestKey": key, "requestNumber": number.to_string(), "attempt": attempt,
            "deadline": deadline.to_string(),
        })
    }

    async fn ask(&self, operation: &str, mut body: Map<String, Json>) -> Option<Json> {
        let after = i64::try_from(ASKING.as_millis()).ok()?;
        let now = SystemClock.now().unix_millis();
        let deadline = Instant::from_unix_millis(now.saturating_add(after)).ok()?;
        let context = self.context("", 0, 1, deadline);
        body.insert("context".to_owned(), context);
        let body = Json::Object(body);
        self.call(CONNECTOR_SERVICE, operation, &body, ASKING).await
    }

    /// Hands the program its configuration; true once it can use it.
    pub(crate) async fn configure(&self, document: &str) -> bool {
        let mut body = Map::new();
        body.insert("configVersion".to_owned(), json!(self.version));
        body.insert("document".to_owned(), json!(document));
        let answer = self.ask("Configure", body).await;
        answer.is_some_and(|a| text(&a, "state") == Some("CONFIGURE_STATE_READY"))
    }

    async fn checked(&self) -> Option<HealthAnswer> {
        let described = self.ask("Describe", Map::new()).await?;
        let health = self.ask("CheckHealth", Map::new()).await?;
        let manifest = described.get("manifest")?;
        let mut types = Vec::new();
        let mut operations = BTreeSet::new();
        for kind in manifest.get("types")?.as_array()? {
            types.push(text(kind, "type")?.to_owned());
            for one in kind.get("operations")?.as_array()? {
                operations.insert(text(one, "name")?.to_owned());
            }
        }
        let state = match text(&health, "state")? {
            "HEALTH_ANSWER_OK" => HealthWord::Ok,
            "HEALTH_ANSWER_LIMITED" => HealthWord::Limited,
            "HEALTH_ANSWER_DOWN" => HealthWord::Down,
            _ => return None,
        };
        Some(HealthAnswer {
            state,
            said: Description {
                // The program proves the certificate of its gate at every call and names this
                // one only; the simulator plays its gate itself.
                gate: self.home.identity(self.gate),
                types,
                version: text(&health, "version")?.to_owned(),
                build_id: digest_of(&health, "buildId")?,
                operations: operations.into_iter().collect(),
                digest: digest_of(health.get("gate")?, "registrationDigest")?,
            },
        })
    }

    async fn sent(&self, request: Exchange) -> Option<Reply> {
        let service = service(&request.operation)?;
        let left = request.deadline.unix_millis();
        let left = left.saturating_sub(SystemClock.now().unix_millis());
        let left = Duration::from_millis(u64::try_from(left).ok()?);
        let mut envelope = self.context(
            &request.request_key,
            request.request_number,
            request.attempt,
            request.deadline,
        );
        if let Some(purpose) = &request.purpose {
            envelope
                .as_object_mut()?
                .insert("purpose".to_owned(), json!(purpose));
        }
        let content: String = request
            .content
            .iter()
            .map(|p| p.reveal_for(&Sent).as_str())
            .collect();
        let body = request_of(envelope, &content)?;
        let answer = self.call(service, &request.operation, &body, left).await?;
        answered(&answer, &request.request_key)
    }

    /// Asks the program what became of an earlier request.
    async fn inquired(&self, inquiry: Inquiry) -> Option<Reply> {
        let left = inquiry.deadline.unix_millis();
        let left = left.saturating_sub(SystemClock.now().unix_millis());
        let left = Duration::from_millis(u64::try_from(left).ok()?);
        let (key, number) = (&inquiry.request_key, inquiry.request_number);
        let mut enquiry = json!({
            "enquiredKey": key, "enquiredNumber": number.to_string(),
            "firstSentAt": inquiry.first_sent_at.to_string(),
            "lastSentAt": inquiry.last_sent_at.to_string(),
            "wasAccepted": inquiry.was_accepted,
        });
        if let Some(at) = inquiry.not_after {
            let fields = enquiry.as_object_mut()?;
            fields.insert("notAfter".to_owned(), at.to_string().into());
        }
        let body = json!({
            "context": self.context(key, number, 1, inquiry.deadline),
            "enquiredOperation": inquiry.operation, "enquiry": enquiry,
        });
        let answer = self.call(CONNECTOR_SERVICE, "GetOutcome", &body, left);
        answered(&answer.await?, key)
    }

    async fn held(&self) -> Option<Vec<CredentialReport>> {
        let health = self.ask("CheckHealth", Map::new()).await?;
        let all = health.get("gate")?.get("credentials")?.as_array()?;
        all.iter().map(credential).collect()
    }
}

/// The content is opened here: to hand it to the program over the sealed channel.
struct Sent;

impl kit_class::Purpose for Sent {
    fn name(&self) -> &'static str {
        "connector.program"
    }
}

/// What this transport does not carry is never done: every such call has no answer.
fn none<T: Send + 'static>() -> Later<'static, Option<T>> {
    Box::pin(std::future::ready(None))
}

impl Program for Remote {
    fn identity(&self) -> String {
        self.expected()
    }

    fn health(&self) -> Later<'_, Option<HealthAnswer>> {
        Box::pin(self.checked())
    }

    fn send(&self, request: Exchange) -> Later<'_, Option<Reply>> {
        Box::pin(self.sent(request))
    }

    fn enquire(&self, inquiry: Inquiry) -> Later<'_, Option<Reply>> {
        Box::pin(self.inquired(inquiry))
    }

    fn read_callback(&self, _: Raw) -> Later<'_, Option<Reading>> {
        none()
    }

    fn write_answer(&self, _: String, _: ConnectorInboundAnswer) -> Later<'_, Option<HttpAnswer>> {
        none()
    }

    fn list_files(&self, _: String, _: String) -> Later<'_, Option<Vec<ListedFile>>> {
        none()
    }

    fn fetch_file(&self, _: String, _: String) -> Later<'_, Option<Vec<String>>> {
        none()
    }

    fn read_file(&self, _: String, _: String, _: Vec<String>) -> Later<'_, Option<FileRead>> {
        none()
    }

    fn put_file(&self, _: String, _: String, _: Vec<Exchange>) -> Later<'_, Option<Vec<Reply>>> {
        none()
    }

    fn credentials(&self, _: String) -> Later<'_, Option<Vec<CredentialReport>>> {
        Box::pin(self.held())
    }

    fn change_credential(
        &self,
        _: String,
        _: String,
        _: ConnectorCredentialAction,
        _: String,
    ) -> Later<'_, Option<GateAnswer<CredentialReport>>> {
        none()
    }

    fn put_target(&self, _: String, _: NewTarget) -> Later<'_, Option<GateAnswer<String>>> {
        none()
    }

    fn test_target(&self, _: String, _: String) -> Later<'_, Option<GateAnswer<()>>> {
        none()
    }

    fn remove_target(&self, _: String, _: String) -> Later<'_, Option<GateAnswer<()>>> {
        none()
    }

    // The order acts in the part itself (`setup.rs`); this program holds no gate to tell.
    fn stop(&self, _: String) -> Later<'_, bool> {
        Box::pin(std::future::ready(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: CNX-001.
    #[test]
    fn an_answer_to_another_request_is_no_answer() {
        let answer = json!({
            "outcome": {"class": "ANSWER_CLASS_DONE"}, "request_key": "a", "state": "active",
        });
        let good = answered(&answer, "a").map(|r| r.class);
        assert_eq!(good, Some(ConnectorAnswerClass::Done));
        assert!(answered(&answer, "b").is_none());
        for unclear in [
            json!({"outcome": {"class": "ANSWER_CLASS_DONE"}}),
            json!({"outcome": {"class": "ANSWER_CLASS_MAYBE"}, "request_key": "a"}),
            json!({"request_key": "a"}),
        ] {
            assert!(answered(&unclear, "a").is_none(), "{unclear}");
        }
    }

    // Verifies: CNX-001.
    #[test]
    fn the_content_cannot_replace_the_envelope() {
        assert!(request_of(json!({}), r#"{"context":{}}"#).is_none());
        assert!(request_of(json!({}), "[1]").is_none());
        assert!(request_of(json!({}), r#"{"phone":"1"}"#).is_some());
    }
}
