// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The provider of SMS behind `wallet-connector`: `Send` of `connector.v1` through
//! `connector.CallDirect`, which records the key before anything leaves (`CNX-021`). Neither
//! the number nor the text is written anywhere here.

use std::fmt::Write as _;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::hmac;
use kit_contract::{Code, Module};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{MessageId, SystemClock};
use kit_program::ask::intention;
use kit_program::client::{self, Request, Target};
use kit_program::tls::CertificateSource;
use kit_request::{Home, Part};
use messages::{Answer, MessageChannel, Parcel, Provider, Waiting};
use serde_json::{Value as Json, json};

/// The longest time of one try, below the time that the module gives a provider.
const TIME: Duration = Duration::from_secs(3);

/// The number and the text are opened here: to hand them over on the sealed channel.
struct SentToConnector;

impl kit_class::Purpose for SentToConnector {
    fn name(&self) -> &'static str {
        "messages.connectors"
    }
}

/// One connector of the type `message_delivery`.
pub(crate) struct Connected {
    pub(crate) source: Arc<dyn CertificateSource>,
    pub(crate) home: Home,
    pub(crate) address: SocketAddr,
    pub(crate) connector: String,
    /// The key of the cell with which the hash of a content is made.
    pub(crate) key: hmac::Key,
    pub(crate) boundaries: Boundaries,
}

fn written(bytes: &[u8]) -> Option<String> {
    let mut text = String::new();
    for byte in bytes {
        write!(text, "{byte:02x}").ok()?;
    }
    Some(text)
}

impl Connected {
    /// The body and the key of the call of one parcel; the same parcel gives the same.
    fn request(&self, parcel: &Parcel) -> Option<(Vec<u8>, String)> {
        let number = parcel.number.as_ref()?.reveal_for(&SentToConnector);
        let key = intention(&["messages.Send", &parcel.key])?;
        let tag = hmac::sign(&self.key, parcel.key.as_bytes());
        let mut id = <[u8; 16]>::try_from(tag.as_ref().get(..16)?).ok()?;
        // The form of a UUID of version 7.
        id[6] = (id[6] & 0x0f) | 0x70;
        id[8] = (id[8] & 0x3f) | 0x80;
        let content = json!({
            "message_id": MessageId::from_bytes(id).ok()?.to_string(),
            "to": number,
            "text": parcel.text.reveal_for(&SentToConnector),
        })
        .to_string();
        let hash = written(hmac::sign(&self.key, content.as_bytes()).as_ref())?;
        let body = json!({
            "connectorId": self.connector,
            "operation": "Send",
            "requestKey": key.as_str(),
            "contentHash": hash,
            "purpose": "one_time_code",
            "contentParts": [content],
        });
        Some((body.to_string().into_bytes(), key.as_str().to_owned()))
    }

    /// Whatever is not a clear answer of the connector is not known: it may have left.
    async fn call(&self, body: &[u8], key: &str) -> Option<Answer> {
        let part = Part::home(Module::Connectors)?;
        let target = Target {
            part,
            address: self.address,
            service: "wallet.v1.ConnectorService",
            boundaries: Boundaries::default(),
        };
        let request = Request {
            operation: "CallDirect",
            module: Some(Module::Messages),
            purpose: "message.Send",
            body,
            time: TIME,
            headers: &[("wallet-key", key)],
        };
        self.boundaries.step_boundary(Boundary::new(
            "messages.connected",
            "send 1",
            Moment::BeforeSending,
        ));
        let clock = Arc::new(SystemClock);
        let answer = client::call(self.source.clone(), self.home, &target, request, clock);
        let answer = answer.await.ok().filter(|answer| answer.status == 200)?;
        let answer: Json = serde_json::from_slice(&answer.body).ok()?;
        match answer.get("class")?.as_str()? {
            "CONNECTOR_ANSWER_CLASS_DONE" | "CONNECTOR_ANSWER_CLASS_ACCEPTED" => {
                let said = answer.get("externalRef").and_then(Json::as_str);
                let said = said.and_then(|said| Code::parse(said).ok());
                said.or_else(|| Code::parse("accepted").ok())
                    .map(Answer::Accepted)
            }
            "CONNECTOR_ANSWER_CLASS_REFUSED" | "CONNECTOR_ANSWER_CLASS_NOT_SENT" => {
                Some(Answer::Refused)
            }
            _ => None,
        }
    }
}

impl Provider for Connected {
    fn name(&self) -> &str {
        &self.connector
    }

    fn channel(&self) -> MessageChannel {
        MessageChannel::Sms
    }

    fn send<'a>(&'a self, parcel: &'a Parcel) -> Waiting<'a, Answer> {
        Box::pin(async move {
            // This connection knows no address of a person.
            let Some((body, key)) = self.request(parcel) else {
                return Answer::Refused;
            };
            self.call(&body, &key).await.unwrap_or(Answer::Unclear)
        })
    }

    fn status<'a>(&'a self, _: &'a str) -> Waiting<'a, Answer> {
        // No enquiry goes over this transport yet.
        Box::pin(async { Answer::Unclear })
    }

    fn repeatable(&self) -> bool {
        true
    }
}
