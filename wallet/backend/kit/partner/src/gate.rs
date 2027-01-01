// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The way to the gate of this connector (contracts/connectors.md §8.5). What the gate does not
//! say plainly is never "nothing was sent".

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use kit_connector::{Call, Detail, Gate, Message, Sent};
use kit_ids::{Instant, SystemClock};
use kit_request::{Home, Part};
use kit_wire::base64;
use kit_wire::call::{CallFault, Place, Request, Steps, call};
use kit_wire::tls::{CertificateSource, Time};
use serde_json::{Value, json};
use tokio::runtime::Handle;

/// The gate at one address, proven by its certificate at each call.
#[derive(Clone)]
pub(crate) struct ToGate {
    pub(crate) source: Arc<dyn CertificateSource>,
    pub(crate) home: Home,
    pub(crate) part: Part,
    pub(crate) address: SocketAddr,
}

/// The fields of the envelope that go on to the gate beside what the kit hands over.
pub(crate) struct Line<'a> {
    pub(crate) gate: &'a ToGate,
    pub(crate) runtime: Handle,
    pub(crate) number: i64,
    pub(crate) attempt: u64,
    pub(crate) purpose: Option<&'a str>,
}

impl ToGate {
    pub(crate) async fn ask(
        &self,
        operation: &str,
        body: &Value,
        time: Duration,
    ) -> Result<Value, CallFault> {
        let place = Place {
            part: self.part,
            address: self.address,
            service: "connector.v1.GateService",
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
        let clock: Time = Arc::new(SystemClock);
        let answer = call(
            self.source.clone(),
            self.home,
            place,
            request,
            clock,
            Steps(&|_| {}),
        )
        .await?;
        let read = (answer.status == 200).then(|| serde_json::from_slice(&answer.body).ok());
        read.flatten().ok_or(CallFault::Unknown)
    }
}

fn detail(answer: &Value) -> Option<(Detail, bool)> {
    // The second word says whether the contract (§5) proves with it that nothing was written.
    Some(match answer.get("detail")?.as_str()? {
        "DETAIL_CONNECT_FAILED" => (Detail::ConnectFailed, true),
        "DETAIL_GATE_UNAVAILABLE" => (Detail::GateUnavailable, true),
        "DETAIL_PERMIT_INVALID" => (Detail::PermitInvalid, true),
        "DETAIL_NOT_REGISTERED" => (Detail::NotRegistered, true),
        "DETAIL_RATE_REACHED" => (Detail::RateReached, true),
        "DETAIL_STOPPED" => (Detail::Stopped, true),
        "DETAIL_TIMEOUT" => (Detail::Timeout, false),
        _ => (Detail::ConnectionLost, false),
    })
}

/// What an answer of the gate means for the message.
fn sent(answer: &Value) -> Sent {
    let detail = detail(answer);
    match (answer.get("written").and_then(Value::as_bool), detail) {
        // The short form of an answer leaves `false` out; then the detail has to prove it.
        (Some(false), detail) => Sent::NotWritten(detail.map_or(Detail::ConnectFailed, |d| d.0)),
        (None, Some((detail, true))) => Sent::NotWritten(detail),
        (Some(true), Some((Detail::Timeout, _))) => Sent::TimedOut,
        (Some(true), _) => {
            let read = || {
                let answer = answer.get("answer")?;
                let status = u16::try_from(answer.get("status")?.as_u64()?).ok()?;
                let body = match answer.get("body") {
                    Some(body) => base64::read(body.as_str()?)?,
                    None => Vec::new(),
                };
                Some(Sent::Answered { status, body })
            };
            read().unwrap_or(Sent::Lost)
        }
        (None, _) => Sent::Lost,
    }
}

impl Gate for Line<'_> {
    fn exchange(&mut self, call: &Call<'_>, message: &Message) -> Sent {
        let left = Duration::from_millis(call.deadline_ms.saturating_sub(call.now_ms));
        let deadline = i64::try_from(call.deadline_ms).ok();
        let Some(Ok(deadline)) = deadline.map(Instant::from_unix_millis) else {
            return Sent::NotWritten(Detail::RequestInvalid);
        };
        let mut body = json!({
            "operation": call.operation, "message": 0, "requestKey": call.request_key,
            "requestNumber": self.number.to_string(), "attempt": self.attempt,
            "deadline": deadline.to_string(), "path": "",
            "body": base64::write(&message.bytes()),
        });
        if let Some(fields) = body.as_object_mut() {
            if let Some((instruction, permit)) = call.statements {
                fields.insert("instruction".to_owned(), instruction.into());
                fields.insert("permit".to_owned(), permit.into());
            } else if let Some(purpose) = self.purpose {
                fields.insert("purpose".to_owned(), purpose.into());
            }
        }
        match self
            .runtime
            .block_on(self.gate.ask("Exchange", &body, left))
        {
            Ok(answer) => sent(&answer),
            Err(CallFault::NotSent) => Sent::NotWritten(Detail::GateUnavailable),
            Err(CallFault::Unknown) => Sent::Lost,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: CNX-013.
    #[test]
    fn only_a_plain_word_of_the_gate_says_that_nothing_left() {
        let not = |answer: &Value| match sent(answer) {
            Sent::NotWritten(detail) => Some(detail),
            _ => None,
        };
        let refused = json!({"written": false, "detail": "DETAIL_PERMIT_INVALID"});
        assert_eq!(not(&refused), Some(Detail::PermitInvalid));
        let short = json!({"detail": "DETAIL_STOPPED"});
        assert_eq!(not(&short), Some(Detail::Stopped));
        for unclear in [
            json!({}),
            json!({"detail": "DETAIL_CONNECTION_LOST"}),
            json!({"detail": "DETAIL_SOMETHING_NEW"}),
            json!({"written": "false"}),
            json!({"written": true}),
            json!({"written": true, "detail": "DETAIL_PERMIT_INVALID"}),
            json!({"written": true, "answer": {"status": 70_000}}),
            json!({"written": true, "answer": {"status": 200, "body": "?"}}),
        ] {
            assert!(matches!(sent(&unclear), Sent::Lost), "{unclear}");
        }
        let late = json!({"written": true, "detail": "DETAIL_TIMEOUT"});
        assert!(matches!(sent(&late), Sent::TimedOut));
    }
}
